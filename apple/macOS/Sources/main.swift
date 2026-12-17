import Cocoa
import InputMethodKit
import ChinglishKit

extension Notification.Name {
    static let chinglishPreferencesDidChange = Notification.Name("ChinglishPreferencesDidChange")
}

private func setupMainMenu(for app: NSApplication) {
    let mainMenu = NSMenu()
    let appItem = NSMenuItem()
    let appMenu = NSMenu()
    appMenu.addItem(
        withTitle: "Close Window",
        action: #selector(NSWindow.performClose(_:)),
        keyEquivalent: "w"
    )
    appItem.submenu = appMenu
    mainMenu.addItem(appItem)
    app.mainMenu = mainMenu
}

enum AppContext {
    static var engine: ChinglishEngine?
    static var server: IMKServer?
}

let app = NSApplication.shared
// Accessory policy keeps the app out of the Dock and Cmd+Tab while letting
// the Settings window become key and interactive when opened.
app.setActivationPolicy(.accessory)
setupMainMenu(for: app)

if let dictURL = Bundle.main.url(forResource: "chinglish", withExtension: "ckdict") {
    do {
        AppContext.engine = try ChinglishEngine(dictionaryURL: dictURL)
    } catch {
        NSLog("[ChinglishKeyboard] Failed to mmap dictionary: %@", String(describing: error))
    }
} else {
    NSLog("[ChinglishKeyboard] Missing chinglish.ckdict in bundle Resources")
}

let bundleId = Bundle.main.bundleIdentifier ?? "com.chinglishkeyboard.inputmethod.ChinglishKeyboard"
AppContext.server = IMKServer(
    name: "ChinglishKeyboard_Connection",
    bundleIdentifier: bundleId
)

app.run()
