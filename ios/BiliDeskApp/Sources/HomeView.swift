import SwiftUI
import UIKit

enum Route: Hashable {
    case video(String)
}

struct HomeView: View {
    @State private var query = ""
    @State private var results: [SearchItem] = []
    @State private var loading = false
    @State private var errorText: String?
    @State private var message: String?
    @State private var recent: [String] = UserDefaults.standard.stringArray(forKey: "recentSearch") ?? []
    @State private var path = NavigationPath()
    @State private var showLogin = false
    @State private var loggedIn = BiliAPI.shared.hasCookie

    private let hotWords = ["Rust", "SwiftUI", "原神", "黑神话悟空", "音乐"]

    var body: some View {
        NavigationStack(path: $path) {
            VStack(spacing: 0) {
                searchBar
                    .padding(.horizontal, 14)
                    .padding(.vertical, 8)

                ScrollView {
                    VStack(alignment: .leading, spacing: 14) {
                        HStack(spacing: 10) {
                            NavigationLink {
                                BangumiListView()
                            } label: {
                                HStack(spacing: 6) {
                                    Image(systemName: "tv")
                                    Text("番剧")
                                }
                                .font(.subheadline.weight(.semibold))
                                .frame(maxWidth: .infinity)
                                .padding(.vertical, 10)
                                .background(Color(.secondarySystemBackground), in: RoundedRectangle(cornerRadius: 10))
                            }
                            .buttonStyle(.plain)

                            NavigationLink {
                                CourseView()
                            } label: {
                                HStack(spacing: 6) {
                                    Image(systemName: "rectangle.stack")
                                    Text("课程合集")
                                }
                                .font(.subheadline.weight(.semibold))
                                .frame(maxWidth: .infinity)
                                .padding(.vertical, 10)
                                .background(Color(.secondarySystemBackground), in: RoundedRectangle(cornerRadius: 10))
                            }
                            .buttonStyle(.plain)
                        }
                        .padding(.top, 4)

                        if loading {
                            HStack {
                                Spacer()
                                ProgressView("搜索中…")
                                Spacer()
                            }
                            .padding(.top, 40)
                        }

                        if let errorText {
                            VStack(spacing: 10) {
                                Text(errorText)
                                    .font(.footnote)
                                    .foregroundColor(.secondary)
                                    .multilineTextAlignment(.center)
                                Button("重试") { submit() }
                                    .buttonStyle(.bordered)
                            }
                            .frame(maxWidth: .infinity)
                            .padding(.top, 30)
                        }

                        if let message, !loading {
                            Text(message)
                                .font(.footnote)
                                .foregroundColor(.secondary)
                                .frame(maxWidth: .infinity)
                                .padding(.top, 20)
                        }

                        if results.isEmpty && !loading && errorText == nil {
                            hotSection
                            if !recent.isEmpty { recentSection }
                        }

                        LazyVStack(spacing: 12) {
                            ForEach(results) { item in
                                NavigationLink(value: Route.video(item.bvid)) {
                                    SearchRow(item: item)
                                }
                                .buttonStyle(.plain)
                            }
                        }
                    }
                    .padding(.horizontal, 14)
                    .padding(.bottom, 24)
                }
            }
            .navigationTitle("BiliDesk")
            .navigationBarTitleDisplayMode(.inline)
            .toolbar {
                ToolbarItem(placement: .navigationBarTrailing) {
                    Button {
                        loggedIn = BiliAPI.shared.hasCookie
                        showLogin = true
                    } label: {
                        Label(loggedIn ? "已登录" : "未登录", systemImage: loggedIn ? "person.crop.circle.fill" : "person.crop.circle")
                    }
                }
            }
            .navigationDestination(for: Route.self) { route in
                switch route {
                case .video(let bvid):
                    VideoDetailView(bvid: bvid)
                }
            }
            .sheet(isPresented: $showLogin) {
                LoginView()
            }
            .onReceive(NotificationCenter.default.publisher(for: UIApplication.willEnterForegroundNotification)) { _ in
                loggedIn = BiliAPI.shared.hasCookie
            }
        }
        .preferredColorScheme(.dark)
    }

    private var searchBar: some View {
        HStack(spacing: 8) {
            HStack(spacing: 6) {
                Image(systemName: "magnifyingglass")
                    .foregroundColor(.secondary)
                TextField("搜索视频，或粘贴 BV 号 / 链接", text: $query)
                    .submitLabel(.search)
                    .autocapitalization(.none)
                    .disableAutocorrection(true)
                    .onSubmit { submit() }
                if !query.isEmpty {
                    Button {
                        query = ""
                    } label: {
                        Image(systemName: "xmark.circle.fill")
                            .foregroundColor(.secondary)
                    }
                    .buttonStyle(.plain)
                }
            }
            .padding(.horizontal, 10)
            .padding(.vertical, 8)
            .background(Color(.secondarySystemBackground), in: RoundedRectangle(cornerRadius: 10))

            Button("搜索") { submit() }
                .buttonStyle(.borderedProminent)
                .disabled(query.trimmingCharacters(in: .whitespacesAndNewlines).isEmpty || loading)
        }
    }

    private var hotSection: some View {
        VStack(alignment: .leading, spacing: 10) {
            Text("热门搜索")
                .font(.footnote.weight(.semibold))
                .foregroundColor(.secondary)
            LazyVGrid(columns: [GridItem(.adaptive(minimum: 84), spacing: 8)], alignment: .leading, spacing: 8) {
                ForEach(hotWords, id: \.self) { word in
                    Button {
                        query = word
                        search(word)
                    } label: {
                        Text(word)
                            .font(.footnote)
                            .lineLimit(1)
                            .padding(.horizontal, 12)
                            .padding(.vertical, 7)
                            .frame(maxWidth: .infinity)
                            .background(Color(.secondarySystemBackground), in: Capsule())
                    }
                    .buttonStyle(.plain)
                }
            }
            Text("也可以直接粘贴视频链接或 BV 号打开")
                .font(.caption)
                .foregroundColor(.secondary)
        }
        .padding(.top, 8)
    }

    private var recentSection: some View {
        VStack(alignment: .leading, spacing: 8) {
            HStack {
                Text("最近搜索")
                    .font(.footnote.weight(.semibold))
                    .foregroundColor(.secondary)
                Spacer()
                Button("清空") {
                    recent = []
                    UserDefaults.standard.removeObject(forKey: "recentSearch")
                }
                .font(.caption)
            }
            ForEach(recent, id: \.self) { word in
                Button {
                    query = word
                    submit()
                } label: {
                    HStack(spacing: 8) {
                        Image(systemName: "clock.arrow.circlepath")
                            .font(.caption)
                            .foregroundColor(.secondary)
                        Text(word)
                            .font(.subheadline)
                            .lineLimit(1)
                        Spacer()
                        Image(systemName: "arrow.up.left")
                            .font(.caption2)
                            .foregroundColor(.secondary)
                    }
                    .padding(.vertical, 6)
                }
                .buttonStyle(.plain)
            }
        }
        .padding(.top, 10)
    }

    private func submit() {
        let text = query.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        if let bvid = BilideskNative.shared.extractBvid(text) {
            saveRecent(text)
            query = ""
            path.append(Route.video(bvid))
            return
        }
        saveRecent(text)
        search(text)
    }

    private func search(_ keyword: String) {
        loading = true
        errorText = nil
        message = nil
        results = []
        Task {
            do {
                let items = try await BiliAPI.shared.search(keyword: keyword)
                await MainActor.run {
                    results = items
                    loading = false
                    if items.isEmpty { message = "没有找到相关视频" }
                }
            } catch {
                await MainActor.run {
                    loading = false
                    errorText = error.localizedDescription
                }
            }
        }
    }

    private func saveRecent(_ word: String) {
        var list = recent.filter { $0 != word }
        list.insert(word, at: 0)
        if list.count > 8 { list = Array(list.prefix(8)) }
        recent = list
        UserDefaults.standard.set(list, forKey: "recentSearch")
    }
}

struct SearchRow: View {
    let item: SearchItem

    var body: some View {
        HStack(alignment: .top, spacing: 10) {
            ZStack(alignment: .bottomTrailing) {
                AsyncImage(url: URL(string: item.cover)) { phase in
                    switch phase {
                    case .success(let image):
                        image.resizable().aspectRatio(contentMode: .fill)
                    case .failure:
                        Image(systemName: "photo")
                            .foregroundColor(.secondary)
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                    default:
                        ProgressView()
                            .frame(maxWidth: .infinity, maxHeight: .infinity)
                    }
                }
                .frame(width: 140, height: 88)
                .background(Color(.tertiarySystemBackground))
                .clipped()
                .cornerRadius(6)

                if !item.duration.isEmpty {
                    Text(item.duration)
                        .font(.caption2.monospacedDigit())
                        .foregroundColor(.white)
                        .padding(.horizontal, 5)
                        .padding(.vertical, 2)
                        .background(.black.opacity(0.65), in: RoundedRectangle(cornerRadius: 4))
                        .padding(4)
                }
            }

            VStack(alignment: .leading, spacing: 5) {
                Text(item.title)
                    .font(.subheadline)
                    .foregroundColor(.primary)
                    .lineLimit(2)
                    .multilineTextAlignment(.leading)
                Spacer(minLength: 0)
                Text(item.author)
                    .font(.caption)
                    .foregroundColor(.secondary)
                    .lineLimit(1)
                HStack(spacing: 4) {
                    Image(systemName: "play.circle")
                    Text(formatCount(item.play))
                    Text("·")
                    Text(item.bvid)
                }
                .font(.caption2)
                .foregroundColor(.secondary)
                .lineLimit(1)
            }
            .frame(height: 88, alignment: .topLeading)
        }
        .contentShape(Rectangle())
    }
}
