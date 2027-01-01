use std::ffi::c_void;

unsafe extern "C" {
    fn fz_empty_store(ctx: *mut c_void);
    fn fz_shrink_store(ctx: *mut c_void, percent: u32);
}

fn mupdf_context() -> Option<*mut c_void> {
    let shown = format!("{:?}", mupdf::Context::get());
    let hex: String = shown
        .split("0x")
        .nth(1)?
        .chars()
        .take_while(char::is_ascii_hexdigit)
        .collect();
    let address = usize::from_str_radix(&hex, 16).ok().filter(|&a| a != 0)?;
    Some(std::ptr::with_exposed_provenance_mut(address))
}

pub fn shrink_mupdf_cache(percent: u32) {
    let Some(ctx) = mupdf_context() else { return };
    unsafe {
        if percent == 0 {
            fz_empty_store(ctx);
        } else {
            fz_shrink_store(ctx, percent);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn finds_the_mupdf_context() {
        assert!(super::mupdf_context().is_some());
    }
}
