import SwiftUI
import UIKit
import CoreImage

struct LoginView: View {
    @Environment(\.dismiss) private var dismiss
    @State private var qr: QrCodeInfo?
    @State private var qrImage: UIImage?
    @State private var statusText = "正在获取二维码…"
    @State private var expired = false
    @State private var failed = false
    @State private var pollTask: Task<Void, Never>?
    @State private var loggedIn = BiliAPI.shared.hasCookie

    var body: some View {
        NavigationStack {
            VStack(spacing: 18) {
                if loggedIn {
                    Image(systemName: "checkmark.seal.fill")
                        .font(.system(size: 52))
                        .foregroundColor(.pink)
                    Text("已登录")
                        .font(.headline)
                    Button("退出登录") {
                        BiliAPI.shared.logout()
                        loggedIn = false
                        start()
                    }
                    .buttonStyle(.bordered)
                } else {
                    if let qrImage {
                        Image(uiImage: qrImage)
                            .interpolation(.none)
                            .resizable()
                            .scaledToFit()
                            .frame(width: 220, height: 220)
                            .padding(10)
                            .background(Color.white, in: RoundedRectangle(cornerRadius: 12))
                            .opacity(expired ? 0.25 : 1)
                    } else {
                        RoundedRectangle(cornerRadius: 12)
                            .fill(Color(.secondarySystemBackground))
                            .frame(width: 220, height: 220)
                            .overlay { ProgressView() }
                    }

                    Text(statusText)
                        .font(.footnote)
                        .foregroundColor(.secondary)
                        .multilineTextAlignment(.center)

                    if expired || failed {
                        Button("刷新二维码") { start() }
                            .buttonStyle(.borderedProminent)
                    }

                    Text("用哔哩哔哩 App 扫码登录，登录态仅保存在本机钥匙串")
                        .font(.caption2)
                        .foregroundColor(.secondary)
                        .multilineTextAlignment(.center)
                        .padding(.horizontal, 30)
                }
            }
            .padding(24)
            .frame(maxWidth: .infinity, maxHeight: .infinity)
            .navigationTitle("B 站账号")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .navigationBarTrailing) {
                    Button("完成") { dismiss() }
                }
            }
        }
        .onAppear { start() }
        .onDisappear { pollTask?.cancel() }
        .preferredColorScheme(.dark)
    }

    private func start() {
        pollTask?.cancel()
        loggedIn = BiliAPI.shared.hasCookie
        if loggedIn {
            statusText = "已登录，可播放更高画质"
            return
        }
        qr = nil
        qrImage = nil
        expired = false
        failed = false
        statusText = "正在获取二维码…"
        pollTask = Task {
            do {
                let info = try await BiliAPI.shared.qrGenerate()
                await MainActor.run {
                    qr = info
                    qrImage = makeQR(info.url)
                    statusText = "请使用哔哩哔哩 App 扫码"
                }
                await poll(key: info.qrcodeKey)
            } catch {
                await MainActor.run {
                    failed = true
                    statusText = "获取二维码失败：\(error.localizedDescription)"
                }
            }
        }
    }

    private func poll(key: String) async {
        while !Task.isCancelled {
            try? await Task.sleep(nanoseconds: 2_000_000_000)
            if Task.isCancelled { return }
            guard let res = try? await BiliAPI.shared.qrPoll(key: key) else { continue }
            await MainActor.run {
                switch res.state {
                case "success":
                    if let cookie = res.cookie, !cookie.isEmpty {
                        BiliAPI.shared.saveCookie(cookie)
                        loggedIn = true
                        statusText = "登录成功"
                    } else {
                        failed = true
                        statusText = "登录成功但未返回凭据"
                    }
                    pollTask?.cancel()
                case "scanned":
                    statusText = "已扫码，请在手机上确认登录"
                case "expired":
                    expired = true
                    statusText = "二维码已过期，点击刷新"
                    pollTask?.cancel()
                case "failed":
                    failed = true
                    statusText = res.message ?? "登录失败，请刷新重试"
                    pollTask?.cancel()
                default:
                    statusText = "请使用哔哩哔哩 App 扫码"
                }
            }
        }
    }

    private func makeQR(_ text: String) -> UIImage? {
        guard let filter = CIFilter(name: "CIQRCodeGenerator") else { return nil }
        filter.setValue(Data(text.utf8), forKey: "inputMessage")
        filter.setValue("M", forKey: "inputCorrectionLevel")
        guard let output = filter.outputImage else { return nil }
        let scaled = output.transformed(by: CGAffineTransform(scaleX: 8, y: 8))
        let context = CIContext()
        guard let cg = context.createCGImage(scaled, from: scaled.extent) else { return nil }
        return UIImage(cgImage: cg)
    }
}
