import Cocoa
import InputMethodKit
import ChinglishKit

enum AppContext {
    static var engine: ChinglishEngine?
    static var server: IMKServer?
}

let app = NSApplication.shared
app.setActivationPolicy(.prohibited)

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
