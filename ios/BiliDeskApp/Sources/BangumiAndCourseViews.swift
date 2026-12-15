import SwiftUI

// MARK: - Bangumi list

struct BangumiListView: View {
    @State private var items: [BangumiItem] = []
    @State private var page = 1
    @State private var hasNext = false
    @State private var loading = false
    @State private var errorText: String?

    var body: some View {
        List {
            if let errorText {
                Text(errorText)
                    .font(.footnote)
                    .foregroundColor(.secondary)
            }
            ForEach(items) { item in
                NavigationLink {
                    BangumiDetailView(seasonId: item.seasonId)
                } label: {
                    HStack(alignment: .top, spacing: 10) {
                        AsyncImage(url: URL(string: item.cover)) { phase in
                            switch phase {
                            case .success(let image):
                                image.resizable().aspectRatio(contentMode: .fill)
                            default:
                                Color(.tertiarySystemBackground)
                            }
                        }
                        .frame(width: 96, height: 64)
                        .clipped()
                        .cornerRadius(6)

                        VStack(alignment: .leading, spacing: 4) {
                            Text(item.title)
                                .font(.subheadline)
                                .lineLimit(2)
                            HStack(spacing: 6) {
                                if !item.score.isEmpty {
                                    Text("评分 \(item.score)")
                                }
                                Text(item.isFinish ? "已完结" : "连载中")
                                if !item.indexShow.isEmpty {
                                    Text(item.indexShow)
                                }
                            }
                            .font(.caption2)
                            .foregroundColor(.secondary)
                            .lineLimit(1)
                        }
                    }
                }
            }
            if hasNext {
                Button {
                    Task { await load(page + 1) }
                } label: {
                    HStack {
                        Spacer()
                        if loading { ProgressView() }
                        Text("下一页")
                        Spacer()
                    }
                }
                .disabled(loading)
            }
        }
        .navigationTitle("番剧")
        .task { await load(1) }
    }

    private func load(_ target: Int) async {
        loading = true
        errorText = nil
        do {
            let result = try await BiliAPI.shared.bangumiList(page: target)
            await MainActor.run {
                items = target == 1 ? result.items : items + result.items
                page = target
                hasNext = result.hasNext
                loading = false
            }
        } catch {
            await MainActor.run {
                loading = false
                errorText = error.localizedDescription
            }
        }
    }
}

// MARK: - Bangumi detail

struct BangumiDetailView: View {
    let seasonId: Int64

    @State private var detail: BangumiDetail?
    @State private var loading = true
    @State private var errorText: String?

    var body: some View {
        Group {
            if loading {
                ProgressView("加载中…")
            } else if let detail {
                VStack(alignment: .leading, spacing: 12) {
                    Text(detail.title)
                        .font(.headline)
                    HStack(spacing: 10) {
                        if !detail.score.isEmpty { Text("评分 \(detail.score)") }
                        if !detail.area.isEmpty { Text(detail.area) }
                    }
                    .font(.caption)
                    .foregroundColor(.secondary)

                    if entries(of: detail).isEmpty {
                        Text("这部番剧暂时没有可播放的选集")
                            .font(.footnote)
                            .foregroundColor(.secondary)
                    } else {
                        NavigationLink {
                            EpisodeListView(title: detail.title, episodes: entries(of: detail))
                        } label: {
                            HStack {
                                Image(systemName: "list.bullet.rectangle")
                                Text("查看全部 \(entries(of: detail).count) 集")
                                Spacer()
                                Image(systemName: "chevron.right")
                                    .font(.caption)
                                    .foregroundColor(.secondary)
                            }
                            .padding(.vertical, 8)
                        }
                        .buttonStyle(.plain)
                    }
                    Spacer()
                }
                .padding(14)
            } else {
                VStack(spacing: 12) {
                    Text(errorText ?? "加载失败")
                        .font(.footnote)
                        .foregroundColor(.secondary)
                    Button("重试") { Task { await load() } }
                        .buttonStyle(.bordered)
                }
            }
        }
        .navigationBarTitleDisplayMode(.inline)
        .task { await load() }
    }

    private func entries(of detail: BangumiDetail) -> [EpisodeEntry] {
        detail.episodes
            .filter { !$0.bvid.isEmpty && $0.cid > 0 }
            .map {
                EpisodeEntry(bvid: $0.bvid, cid: $0.cid, title: $0.title,
                             durationSec: $0.durationSec, cover: "")
            }
    }

    private func load() async {
        loading = true
        errorText = nil
        do {
            let result = try await BiliAPI.shared.bangumiDetail(seasonId: seasonId)
            await MainActor.run {
                detail = result
                loading = false
            }
        } catch {
            await MainActor.run {
                loading = false
                detail = nil
                errorText = error.localizedDescription
            }
        }
    }
}

// MARK: - Creator series / course

struct CourseView: View {
    @State private var bvid = ""
    @State private var info: CourseInfo?
    @State private var status: String?
    @State private var loading = false

    var body: some View {
        VStack(alignment: .leading, spacing: 12) {
            Text("输入合集里任意一个视频的 BV 号，查看整套课程")
                .font(.footnote)
                .foregroundColor(.secondary)
            HStack(spacing: 8) {
                TextField("例如 BV1UbmgBFExH", text: $bvid)
                    .textFieldStyle(.roundedBorder)
                    .autocapitalization(.none)
                    .disableAutocorrection(true)
                Button("查看") {
                    Task { await submit() }
                }
                .buttonStyle(.borderedProminent)
                .disabled(loading || bvid.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty)
            }
            if loading {
                ProgressView("加载中…")
            }
            if let status {
                Text(status)
                    .font(.footnote)
                    .foregroundColor(.secondary)
            }
            if let info {
                NavigationLink {
                    EpisodeListView(title: info.title, episodes: entries(of: info))
                } label: {
                    HStack {
                        Image(systemName: "rectangle.stack")
                        VStack(alignment: .leading, spacing: 2) {
                            Text(info.title).font(.subheadline).lineLimit(1)
                            Text("共 \(info.epCount) 集").font(.caption).foregroundColor(.secondary)
                        }
                        Spacer()
                        Image(systemName: "chevron.right")
                            .font(.caption)
                            .foregroundColor(.secondary)
                    }
                    .padding(.vertical, 8)
                }
                .buttonStyle(.plain)
            }
            Spacer()
        }
        .padding(14)
        .navigationTitle("课程合集")
    }

    private func entries(of info: CourseInfo) -> [EpisodeEntry] {
        info.episodes
            .filter { !$0.bvid.isEmpty && $0.cid > 0 }
            .map {
                EpisodeEntry(bvid: $0.bvid, cid: $0.cid, title: $0.title,
                             durationSec: $0.durationSec, cover: $0.cover)
            }
    }

    private func submit() async {
        loading = true
        status = nil
        info = nil
        do {
            let result = try await BiliAPI.shared.course(bvid: bvid.trimmingCharacters(in: .whitespacesAndNewlines))
            await MainActor.run {
                loading = false
                if let result {
                    if entries(of: result).isEmpty {
                        status = "这个合集暂时没有可播放的选集"
                    } else {
                        info = result
                    }
                } else {
                    status = "这个视频不属于任何合集"
                }
            }
        } catch {
            await MainActor.run {
                loading = false
                status = error.localizedDescription
            }
        }
    }
}

// MARK: - Shared episode picker

struct EpisodeListView: View {
    let title: String
    let episodes: [EpisodeEntry]

    @State private var playing: EpisodeEntry?

    var body: some View {
        List {
            ForEach(episodes) { ep in
                Button {
                    playing = ep
                } label: {
                    HStack(spacing: 8) {
                        Text(label(for: ep))
                            .font(.subheadline)
                            .lineLimit(2)
                        Spacer()
                        if ep.durationSec > 0 {
                            Text(formatDuration(ep.durationSec))
                                .font(.caption2)
                                .foregroundColor(.secondary)
                        }
                    }
                }
                .buttonStyle(.plain)
            }
        }
        .navigationTitle(title)
        .navigationBarTitleDisplayMode(.inline)
        .fullScreenCover(item: $playing) { ep in
            PlayerView(bvid: ep.bvid, cid: ep.cid, title: ep.title, duration: ep.durationSec)
        }
    }

    private func label(for ep: EpisodeEntry) -> String {
        let number = (episodes.firstIndex(of: ep) ?? 0) + 1
        return "\(number). \(ep.title.isEmpty ? "第 \(number) 集" : ep.title)"
    }
}
