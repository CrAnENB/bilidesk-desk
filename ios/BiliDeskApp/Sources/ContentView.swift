import SwiftUI

struct ContentView: View {
    @State private var output = "Rust core: \(BilideskNative.shared.version)\nTap a button to exercise the native library."
    @State private var busy = false

    var body: some View {
        NavigationStack {
            ScrollView {
                VStack(alignment: .leading, spacing: 12) {
                    Text(output)
                        .font(.system(.footnote, design: .monospaced))
                        .frame(maxWidth: .infinity, alignment: .leading)
                        .padding()
                        .background(Color(.secondarySystemBackground))
                        .cornerRadius(8)

                    action("1. Core version / BV↔AV / quality / WBI vector") { runSelfTest() }
                    action("2. Parse BV from text") {
                        run {
                            BilideskNative.shared.extractBvid("看看这个 https://www.bilibili.com/video/BV17x411w7KC?p=1")
                        }
                    }
                    action("3. Danmaku XML → JSON") {
                        let xml = "<i><d p=\"1.5,1,25,16777215,0,0,0,0\">前方高能</d></i>"
                        run { BilideskNative.shared.danmakuXmlToJson(xml) }
                    }
                    action("4. Subtitle JSON → SRT") {
                        let json = "{\"body\":[{\"from\":0,\"to\":1.5,\"content\":\"hi\"}]}"
                        run { BilideskNative.shared.subtitleToSrt(json) }
                    }
                    action("5. Network: view(BV17x411w7KC)") {
                        run {
                            BilideskNative.shared.ensureClient()
                            return BilideskNative.shared.viewJson(bvid: "BV17x411w7KC")
                        }
                    }
                    action("6. Network: search(bilibili)") {
                        run {
                            BilideskNative.shared.ensureClient()
                            return BilideskNative.shared.searchJson(keyword: "bilibili")
                        }
                    }
                }
                .padding()
            }
            .navigationTitle("BiliDesk Rust Core")
            .overlay {
                if busy { ProgressView().padding().background(.regularMaterial, in: Capsule()) }
            }
        }
    }

    private func action(_ label: String, _ block: @escaping () -> Void) -> some View {
        Button(action: block) {
            Text(label).frame(maxWidth: .infinity, alignment: .leading)
        }
        .buttonStyle(.bordered)
        .disabled(busy)
    }

    private func run(_ block: @escaping () -> String?) {
        busy = true
        BilideskNative.shared.background(block) { result in
            output = "RESULT:\n\(result)"
            busy = false
        }
    }

    private func runSelfTest() {
        run {
            let n = BilideskNative.shared
            let bv = n.avToBv(2) ?? "nil"
            let aid = n.bvToAv("BV17x411w7KC")
            let qn = n.qualityLabel(80) ?? "nil"
            let mixin = n.wbiMixinKey(
                img: "7cd084941338484aae1ad9425b84077c",
                sub: "4932caff0ff746eab6f01bf08b70ac45") ?? "nil"
            return """
            core   = \(n.version)
            av2bv  = \(bv) (expect BV1xx411c7mD)
            bv2av  = \(aid) (expect 170001)
            qn=80  = \(qn) (expect 1080P)
            mixin  = \(mixin) (expect ea1db124af3c7062474693fa704f4ff8)
            """
        }
    }
}
