// MROS's PDF text helper (R2.1b): a paper's text, read by Apple's PDFKit, the engine Preview
// uses. No third-party code. MROS starts it only inside its sandbox, with no network and its
// own time limit, on a private copy of one PDF (`fulltext::parse_pdf_confined`).
//
// Usage: mros-pdftext <in.pdf> <out.json>
// Writes {"title", "pageCount", "pages": [{"page", "text"}], "cut"} or {"error"}.
import Foundation
import PDFKit

let maxPages = 300
let maxChars = 2_000_000

func finish(_ value: [String: Any], to path: String, code: Int32) -> Never {
    if let data = try? JSONSerialization.data(withJSONObject: value) {
        try? data.write(to: URL(fileURLWithPath: path))
    }
    exit(code)
}

let args = CommandLine.arguments
guard args.count == 3 else {
    FileHandle.standardError.write("usage: mros-pdftext <in.pdf> <out.json>\n".data(using: .utf8)!)
    exit(2)
}
let out = args[2]
guard let doc = PDFDocument(url: URL(fileURLWithPath: args[1])) else {
    finish(["error": "the file is not a PDF PDFKit can read"], to: out, code: 3)
}
if doc.isEncrypted || doc.isLocked {
    finish(["error": "the PDF is encrypted"], to: out, code: 3)
}
var pages: [[String: Any]] = []
var total = 0
var cut = doc.pageCount > maxPages
for i in 0..<min(doc.pageCount, maxPages) {
    guard let page = doc.page(at: i) else { continue }
    var text = page.string ?? ""
    if total + text.count > maxChars {
        text = String(text.prefix(max(0, maxChars - total)))
        cut = true
    }
    total += text.count
    pages.append(["page": i + 1, "text": text])
    if cut && total >= maxChars { break }
}
let title = (doc.documentAttributes?[PDFDocumentAttribute.titleAttribute] as? String) ?? ""
finish(["title": title, "pageCount": doc.pageCount, "pages": pages, "cut": cut], to: out, code: 0)
