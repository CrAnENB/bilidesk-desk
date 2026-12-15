import SwiftUI
import UIKit

struct VideoDetailView: View {
    let bvid: String

    @State private var info: VideoInfo?
    @State private var loading = true
    @State private var errorText: String?
    @State private var pageIndex = 0
    @State private var showPlayer = false
    @State private var descExpanded = false
    @State private var copied = false

    var body: some View {
        ScrollView {
            if loading {
                ProgressView("加载中…")
                    .padding(.top, 80)
            } else if let info {
                content(info)
            } else {
                VStack(spacing: 12) {
                    Text(errorText ?? "加载失败")
                        .font(.footnote)
                        .foregroundColor(.secondary)
                        .multilineTextAlignment(.center)
                    Button("重试") { Task { await load() } }
                        .buttonStyle(.bordered)
                }
                .padding(.top, 80)
                .padding(.horizontal, 24)
                .frame(maxWidth: .infinity)
            }
        }
        .background(Color(.systemBackground))
        .navigationBarTitleDisplayMode(.inline)
        .task { await load() }
        .fullScreenCover(isPresented: $showPlayer) {
            if let info {
                let page = currentPage(of: info)
                PlayerView(
                    bvid: info.bvid,
                    cid: page.cid,
                    title: page.part.isEmpty ? info.title : "P\(page.page) \(page.part)",
                    duration: page.duration > 0 ? page.duration : info.duration
                )
            }
        }
    }

    @ViewBuilder
    private func content(_ info: VideoInfo) -> some View {
        VStack(alignment: .leading, spacing: 14) {
            AsyncImage(url: URL(string: info.pic)) { phase in
                switch phase {
                case .success(let image):
                    image.resizable().aspectRatio(contentMode: .fill)
                case .failure:
                    ZStack {
                        Color(.tertiarySystemBackground)
                        Image(systemName: "photo").font(.largeTitle).foregroundColor(.secondary)
                    }
                default:
                    ZStack {
                        Color(.tertiarySystemBackground)
                        ProgressView()
                    }
                }
            }
            .frame(maxWidth: .infinity)
            .aspectRatio(16.0 / 9.0, contentMode: .fit)
            .clipped()
            .overlay(alignment: .bottomTrailing) {
                Text(formatDuration(info.duration))
                    .font(.caption.monospacedDigit())
                    .foregroundColor(.white)
                    .padding(.horizontal, 6)
                    .padding(.vertical, 3)
                    .background(.black.opacity(0.65), in: RoundedRectangle(cornerRadius: 4))
                    .padding(8)
            }

            VStack(alignment: .leading, spacing: 8) {
                Text(info.title)
                    .font(.headline)
                    .fixedSize(horizontal: false, vertical: true)

                Text(info.owner.name)
                    .font(.subheadline)
                    .foregroundColor(Color(red: 0.98, green: 0.45, blue: 0.68))

                HStack(spacing: 14) {
                    statLabel("play.rectangle", formatCount(info.stat.view))
                    statLabel("text.bubble", formatCount(info.stat.danmaku))
                    statLabel("hand.thumbsup", formatCount(info.stat.like))
                    statLabel("bitcoinsign.circle", formatCount(info.stat.coin))
                    statLabel("star", formatCount(info.stat.favorite))
                }
                .font(.caption)
                .foregroundColor(.secondary)

                if !formatTimestamp(info.pubdate).isEmpty {
                    Text("发布于 \(formatTimestamp(info.pubdate))")
                        .font(.caption2)
                        .foregroundColor(.secondary)
                }
            }
            .padding(.horizontal, 14)

            if info.pages.count > 1 {
                Menu {
                    ForEach(Array(info.pages.enumerated()), id: \.element.id) { idx, page in
                        Button {
                            pageIndex = idx
                        } label: {
                            if idx == pageIndex {
                                Label("P\(page.page) \(page.part)", systemImage: "checkmark")
                            } else {
                                Text("P\(page.page) \(page.part)")
                            }
                        }
                    }
                } label: {
                    let page = currentPage(of: info)
                    HStack {
                        Image(systemName: "list.bullet.rectangle")
                        Text("P\(page.page) \(page.part)")
                            .lineLimit(1)
                        Spacer()
                        Text(formatDuration(page.duration))
                            .font(.caption.monospacedDigit())
                            .foregroundColor(.secondary)
                        Image(systemName: "chevron.up.chevron.down")
                            .font(.caption2)
                            .foregroundColor(.secondary)
                    }
                    .font(.subheadline)
                    .padding(.horizontal, 12)
                    .padding(.vertical, 10)
                    .background(Color(.secondarySystemBackground), in: RoundedRectangle(cornerRadius: 10))
                }
                .padding(.horizontal, 14)
            }

            Button {
                showPlayer = true
            } label: {
                HStack {
                    Image(systemName: "play.fill")
                    Text("播放视频")
                        .font(.headline)
                }
                .frame(maxWidth: .infinity)
                .padding(.vertical, 12)
                .background(Color(red: 0.98, green: 0.45, blue: 0.68), in: RoundedRectangle(cornerRadius: 12))
                .foregroundColor(.white)
            }
            .padding(.horizontal, 14)

            HStack(spacing: 10) {
                Button {
                    UIPasteboard.general.string = "https://www.bilibili.com/video/\(info.bvid)"
                    copied = true
                    Task {
                        try? await Task.sleep(nanoseconds: 1_500_000_000)
                        await MainActor.run { copied = false }
                    }
                } label: {
                    Label(copied ? "已复制" : "复制链接", systemImage: copied ? "checkmark" : "doc.on.doc")
                        .font(.footnote)
                        .frame(maxWidth: .infinity)
                        .padding(.vertical, 9)
                        .background(Color(.secondarySystemBackground), in: RoundedRectangle(cornerRadius: 10))
                }
                .buttonStyle(.plain)

                if let url = URL(string: "https://www.bilibili.com/video/\(info.bvid)") {
                    Link(destination: url) {
                        Label("在浏览器打开", systemImage: "safari")
                            .font(.footnote)
                            .frame(maxWidth: .infinity)
                            .padding(.vertical, 9)
                            .background(Color(.secondarySystemBackground), in: RoundedRectangle(cornerRadius: 10))
                    }
                }
            }
            .padding(.horizontal, 14)

            if !info.desc.isEmpty {
                VStack(alignment: .leading, spacing: 6) {
                    Text(info.desc)
                        .font(.footnote)
                        .foregroundColor(.secondary)
                        .lineLimit(descExpanded ? nil : 4)
                    if info.desc.count > 80 {
                        Button(descExpanded ? "收起" : "展开简介") {
                            descExpanded.toggle()
                        }
                        .font(.caption)
                    }
                }
                .frame(maxWidth: .infinity, alignment: .leading)
                .padding(12)
                .background(Color(.secondarySystemBackground), in: RoundedRectangle(cornerRadius: 10))
                .padding(.horizontal, 14)
            }
        }
        .padding(.bottom, 24)
    }

    private func statLabel(_ icon: String, _ text: String) -> some View {
        HStack(spacing: 3) {
            Image(systemName: icon)
            Text(text)
        }
    }

    private func currentPage(of info: VideoInfo) -> VideoPage {
        if info.pages.indices.contains(pageIndex) {
            return info.pages[pageIndex]
        }
        return VideoPage(cid: info.cid, page: 1, part: "", duration: info.duration)
    }

    private func load() async {
        loading = true
        errorText = nil
        do {
            let result = try await BiliAPI.shared.view(bvid: bvid)
            await MainActor.run {
                info = result
                pageIndex = 0
                loading = false
            }
        } catch {
            await MainActor.run {
                loading = false
                info = nil
                errorText = error.localizedDescription
            }
        }
    }
}
