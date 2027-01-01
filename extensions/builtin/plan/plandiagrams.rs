use std::collections::HashMap;
use std::sync::mpsc::{self, Receiver, TryRecvError};

use crate::mermaid::Diagram;

pub type Draw = fn(&[String]) -> Vec<Option<Diagram>>;

struct Drawing {
    sources: Vec<String>,
    arrive: Receiver<Vec<Option<Diagram>>>,
}

pub struct Diagrams {
    draw: Draw,
    drawn: HashMap<String, Option<Diagram>>,
    drawing: Option<Drawing>,
}

impl Diagrams {
    pub fn new(draw: Draw) -> Self {
        Diagrams {
            draw,
            drawn: HashMap::new(),
            drawing: None,
        }
    }

    pub fn want(&mut self, sources: &[String]) {
        self.drawn.retain(|source, _| sources.contains(source));
        if self.drawing.is_some() {
            return;
        }
        let mut missing: Vec<String> = Vec::new();
        for source in sources {
            if !self.drawn.contains_key(source) && !missing.contains(source) {
                missing.push(source.clone());
            }
        }
        if missing.is_empty() {
            return;
        }
        let (tx, rx) = mpsc::channel();
        let (draw, asked) = (self.draw, missing.clone());
        std::thread::spawn(move || {
            let readable = |diagram: &Diagram| {
                diagram
                    .rasterize(
                        1,
                        crate::viewer::FALLBACK_INK,
                        crate::viewer::FALLBACK_PAPER,
                    )
                    .is_some()
            };
            let drawn = draw(&asked)
                .into_iter()
                .map(|diagram| diagram.filter(readable))
                .collect();
            let _ = tx.send(drawn);
        });
        self.drawing = Some(Drawing {
            sources: missing,
            arrive: rx,
        });
    }

    pub fn receive(&mut self) -> bool {
        let Some(drawing) = &self.drawing else {
            return false;
        };
        let drawn = match drawing.arrive.try_recv() {
            Ok(drawn) => Some(drawn),
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => None,
        };
        let sources = self
            .drawing
            .take()
            .expect("a drawing is on its way")
            .sources;
        match drawn {
            Some(drawn) => {
                assert_eq!(drawn.len(), sources.len(), "one drawing per source");
                self.drawn.extend(sources.into_iter().zip(drawn));
            }
            None => self.drawn.extend(sources.into_iter().map(|s| (s, None))),
        }
        true
    }

    pub fn is_drawing(&self) -> bool {
        self.drawing.is_some()
    }

    pub fn get(&self, source: &str) -> Option<&Diagram> {
        self.drawn.get(source)?.as_ref()
    }

    #[cfg(test)]
    pub fn settle(&mut self) {
        let Some(Drawing { sources, arrive }) = self.drawing.take() else {
            return;
        };
        let drawn = arrive
            .recv_timeout(std::time::Duration::from_secs(5))
            .expect("the drawing arrives");
        self.drawn.extend(sources.into_iter().zip(drawn));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SQUARE: &str = r#"<svg xmlns="http://www.w3.org/2000/svg" width="40" height="20"></svg>"#;

    fn squares(sources: &[String]) -> Vec<Option<Diagram>> {
        sources
            .iter()
            .map(|source| (source != "broken").then(|| Diagram::new(SQUARE).expect("has a size")))
            .collect()
    }

    #[test]
    fn sources_are_drawn_once_and_one_that_cannot_be_stays_undrawn() {
        let mut diagrams = Diagrams::new(squares);
        let sources = vec!["graph LR".to_owned(), "broken".to_owned()];
        diagrams.want(&sources);
        diagrams.settle();
        assert_eq!(diagrams.get("graph LR").map(|d| d.size), Some((40, 20)));
        assert!(diagrams.get("broken").is_none());
        diagrams.want(&sources);
        assert!(diagrams.drawing.is_none());
    }

    #[test]
    fn a_source_no_longer_wanted_is_forgotten() {
        let mut diagrams = Diagrams::new(squares);
        diagrams.want(&["graph LR".to_owned()]);
        diagrams.settle();
        diagrams.want(&["graph TD".to_owned()]);
        diagrams.settle();
        assert!(diagrams.get("graph LR").is_none());
        assert!(diagrams.get("graph TD").is_some());
    }
}
