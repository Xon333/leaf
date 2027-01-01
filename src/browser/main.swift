import AppKit

let environment = ProcessInfo.processInfo.environment
signal(SIGPIPE, SIG_IGN)
let app = NSApplication.shared

if environment["LEAF_DESIGN_SHOT"] != nil {
    DesignShot.run()
}

if environment["LEAF_BROWSER_SURFACE"] == "terminal" {
    app.setActivationPolicy(.prohibited)
    let surface = Surface(output: LeafOutput())
    let menus = AppDelegate(browser: surface.browser)
    app.mainMenu = menus.menu()
    DispatchQueue.main.async { surface.start() }
    withExtendedLifetime((surface, menus)) { app.run() }
    exit(0)
}

guard let session = environment["REX_SESSION"], !session.isEmpty,
      let block = environment["REX_BLOCK"], !block.isEmpty else {
    FileHandle.standardError.write(Data("leaf: the browser needs REX_SESSION and REX_BLOCK; open it from a Rex pane.\n".utf8))
    exit(1)
}
app.setActivationPolicy(.accessory)
let browser = Browser(host: .rex(session: session, block: block))
let delegate = AppDelegate(browser: browser)
app.delegate = delegate
app.run()
