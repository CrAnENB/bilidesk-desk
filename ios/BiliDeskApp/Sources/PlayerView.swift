import SwiftUI
import AVFoundation
import UIKit

// MARK: - Media proxy (AVAssetResourceLoader delegate)

/// Serves Bilibili CDN media through AVPlayer while injecting the Referer/UA
/// headers the CDN requires. Upstream is still plain HTTPS with Range support.
final class StreamLoader: NSObject, AVAssetResourceLoaderDelegate {
    private let upstream: URL
    private let headers: [String: String]
    private let session: URLSession
    private let handlerQueue: DispatchQueue

    init(upstream: URL, headers: [String: String], queue: DispatchQueue) {
        self.upstream = upstream
        self.headers = headers
        self.handlerQueue = queue
        let config = URLSessionConfiguration.ephemeral
        config.requestCachePolicy = .reloadIgnoringLocalCacheData
        config.timeoutIntervalForRequest = 20
        self.session = URLSession(configuration: config)
        super.init()
    }

    func resourceLoader(_ resourceLoader: AVAssetResourceLoader,
                        shouldWaitForLoadingOfRequestedResource loadingRequest: AVAssetResourceLoadingRequest) -> Bool {
        var request = URLRequest(url: upstream)
        for (key, value) in headers { request.setValue(value, forHTTPHeaderField: key) }
        let dataRequest = loadingRequest.dataRequest
        let offset = dataRequest?.requestedOffset ?? 0
        let length = dataRequest?.requestedLength ?? 0
        let rangeEnd = length > 0 ? offset + Int64(length) - 1 : max(offset, 1)
        request.setValue("bytes=\(offset)-\(rangeEnd)", forHTTPHeaderField: "Range")

        let task = session.dataTask(with: request) { [weak self] data, response, error in
            guard let self else { return }
            let finish = {
                if loadingRequest.isCancelled { return }
                if let error = error {
                    loadingRequest.finishLoading(with: error)
                    return
                }
                guard let http = response as? HTTPURLResponse else {
                    let err = NSError(domain: "BiliDesk", code: -1,
                                      userInfo: [NSLocalizedDescriptionKey: "无效的网络响应"])
                    loadingRequest.finishLoading(with: err)
                    return
                }
                if let info = loadingRequest.contentInformationRequest {
                    if let mime = http.mimeType { info.contentType = mime }
                    info.isByteRangeAccessSupported = true
                    if let contentRange = http.value(forHTTPHeaderField: "Content-Range"),
                       let total = contentRange.split(separator: "/").last,
                       let totalLength = Int64(total) {
                        info.contentLength = totalLength
                    } else if http.statusCode == 200 {
                        let full = http.expectedContentLength > 0 ? http.expectedContentLength : Int64(data?.count ?? 0)
                        info.contentLength = full
                    }
                }
                if length > 0, let data = data, let dataRequest = loadingRequest.dataRequest {
                    if http.statusCode == 206 {
                        dataRequest.respond(with: data)
                    } else if http.statusCode == 200 {
                        let start = Int(offset)
                        if start < data.count {
                            let end = min(data.count, start + Int(length))
                            dataRequest.respond(with: data.subdata(in: start..<end))
                        }
                    }
                }
                loadingRequest.finishLoading()
            }
            self.handlerQueue.async(execute: finish)
        }
        task.resume()
        return true
    }
}

// MARK: - Player layer

final class PlayerSurfaceView: UIView {
    override static var layerClass: AnyClass { AVPlayerLayer.self }
    var playerLayer: AVPlayerLayer { layer as! AVPlayerLayer }
}

struct PlayerSurface: UIViewRepresentable {
    let player: AVPlayer

    func makeUIView(context: Context) -> PlayerSurfaceView {
        let view = PlayerSurfaceView()
        view.backgroundColor = .black
        view.playerLayer.videoGravity = .resizeAspect
        view.playerLayer.player = player
        return view
    }

    func updateUIView(_ uiView: PlayerSurfaceView, context: Context) {
        if uiView.playerLayer.player !== player {
            uiView.playerLayer.player = player
        }
    }
}

// MARK: - Danmaku overlay

struct DanmakuFlight: Identifiable {
    let id = UUID()
    let text: String
    let color: Color
    let mode: Int32
    let lane: Int
    let start: Double
    let duration: Double
    let width: CGFloat
}

struct DanmakuLayer: View {
    let player: AVPlayer
    let flights: [DanmakuFlight]

    var body: some View {
        GeometryReader { geo in
            TimelineView(.animation(minimumInterval: 1.0 / 30.0, paused: false)) { _ in
                let now = player.currentTime().seconds
                let size = geo.size
                ZStack(alignment: .topLeading) {
                    ForEach(flights) { flight in
                        Text(flight.text)
                            .font(.system(size: 15, weight: .semibold))
                            .foregroundColor(flight.color)
                            .lineLimit(1)
                            .fixedSize()
                            .shadow(color: .black.opacity(0.85), radius: 1, x: 0, y: 1)
                            .offset(x: xOffset(flight, now: now, size: size),
                                    y: yOffset(flight, size: size))
                    }
                }
                .frame(width: size.width, height: size.height, alignment: .topLeading)
            }
        }
        .clipped()
    }

    private func xOffset(_ flight: DanmakuFlight, now: Double, size: CGSize) -> CGFloat {
        if flight.mode == 4 || flight.mode == 5 {
            return max(0, (size.width - flight.width) / 2)
        }
        let progress = max(0, min(1, (now - flight.start) / flight.duration))
        return size.width - CGFloat(progress) * (size.width + flight.width)
    }

    private func yOffset(_ flight: DanmakuFlight, size: CGSize) -> CGFloat {
        let videoHeight = min(size.height, size.width * 9.0 / 16.0)
        let top = (size.height - videoHeight) / 2.0
        let line = CGFloat(flight.lane) * 26.0
        if flight.mode == 4 {
            return top + videoHeight - 34.0 - line
        }
        return top + 10.0 + line
    }
}

// MARK: - Player screen

struct PlayerView: View {
    let bvid: String
    let cid: Int64
    let title: String
    let duration: Int64

    @Environment(\.dismiss) private var dismiss

    @State private var player: AVPlayer?
    @State private var loader: StreamLoader?
    @State private var statusObserver: NSKeyValueObservation?
    @State private var timeObserver: Any?
    @State private var qualities: [Int32] = []
    @State private var selectedQn: Int32 = 80
    @State private var danmaku: [RawDanmaku] = []
    @State private var showDanmaku = true
    @State private var flights: [DanmakuFlight] = []
    @State private var cursor = 0
    @State private var nextLane = 0
    @State private var nextStaticLane = 0
    @State private var laneFree: [Double] = Array(repeating: 0, count: 6)
    @State private var lastTick = -1.0
    @State private var currentTime: Double = 0
    @State private var seekTarget: Double = 0
    @State private var isScrubbing = false
    @State private var totalDuration: Double = 0
    @State private var isPlaying = false
    @State private var loadingStream = true
    @State private var isReady = false
    @State private var errorText: String?
    @State private var controlsVisible = true
    @State private var hideTask: Task<Void, Never>?
    @State private var sessionTask: Task<Void, Never>?

    private let laneCount = 6

    var body: some View {
        ZStack {
            Color.black.ignoresSafeArea()

            if let player {
                PlayerSurface(player: player)
                    .ignoresSafeArea()
                if showDanmaku {
                    DanmakuLayer(player: player, flights: flights)
                        .ignoresSafeArea()
                        .allowsHitTesting(false)
                }
            }

            if loadingStream {
                ProgressView("正在解析视频…")
                    .tint(.white)
                    .foregroundColor(.white)
                    .padding(18)
                    .background(.black.opacity(0.55), in: RoundedRectangle(cornerRadius: 12))
            }

            if let errorText {
                errorOverlay(errorText)
            }

            controlsOverlay
        }
        .statusBarHidden(true)
        .onAppear { start() }
        .onDisappear { cleanup() }
    }

    // MARK: controls

    private var controlsOverlay: some View {
        VStack(spacing: 0) {
            HStack(spacing: 12) {
                Button {
                    dismiss()
                } label: {
                    Image(systemName: "chevron.down")
                        .font(.title3.weight(.semibold))
                        .foregroundColor(.white)
                        .frame(width: 40, height: 40)
                        .background(.black.opacity(0.35), in: Circle())
                }
                Text(title)
                    .font(.subheadline.weight(.semibold))
                    .foregroundColor(.white)
                    .lineLimit(1)
                Spacer()
            }
            .padding(.horizontal, 14)
            .padding(.top, 8)
            .opacity(controlsVisible ? 1 : 0)
            .allowsHitTesting(controlsVisible)

            Spacer()

            if controlsVisible {
                VStack(spacing: 10) {
                    HStack(spacing: 8) {
                        Text(timeString(isScrubbing ? seekTarget : currentTime))
                            .font(.caption.monospacedDigit())
                            .foregroundColor(.white)
                        Slider(
                            value: Binding(
                                get: { isScrubbing ? seekTarget : currentTime },
                                set: { value in
                                    seekTarget = value
                                    isScrubbing = true
                                }
                            ),
                            in: 0...max(totalDuration, 1),
                            onEditingChanged: { editing in
                                if editing {
                                    isScrubbing = true
                                } else {
                                    let target = seekTarget
                                    isScrubbing = false
                                    player?.seek(
                                        to: CMTime(seconds: target, preferredTimescale: 600),
                                        toleranceBefore: .zero,
                                        toleranceAfter: .zero
                                    ) { _ in
                                        DispatchQueue.main.async {
                                            currentTime = target
                                            lastTick = target
                                            flights = []
                                            if !danmaku.isEmpty {
                                                cursor = danmaku.firstIndex { $0.time > target } ?? danmaku.count
                                            }
                                        }
                                    }
                                    scheduleHide()
                                }
                            }
                        )
                        .tint(.white)
                        Text(timeString(totalDuration))
                            .font(.caption.monospacedDigit())
                            .foregroundColor(.white.opacity(0.85))
                    }

                    HStack(spacing: 16) {
                        Button {
                            togglePlay()
                        } label: {
                            Image(systemName: isPlaying ? "pause.fill" : "play.fill")
                                .font(.title2)
                                .foregroundColor(.white)
                                .frame(width: 44, height: 44)
                        }

                        Spacer()

                        Button {
                            showDanmaku.toggle()
                            if !showDanmaku { flights = [] }
                            scheduleHide()
                        } label: {
                            Image(systemName: showDanmaku ? "text.bubble.fill" : "text.bubble")
                                .font(.title3)
                                .foregroundColor(.white)
                                .frame(width: 44, height: 44)
                        }

                        qualityMenu
                    }
                }
                .padding(.horizontal, 14)
                .padding(.top, 26)
                .padding(.bottom, 10)
                .background(
                    LinearGradient(colors: [.clear, .black.opacity(0.7)],
                                   startPoint: .top, endPoint: .bottom)
                )
                .transition(.opacity)
            }
        }
        .animation(.easeInOut(duration: 0.2), value: controlsVisible)
        .contentShape(Rectangle())
        .onTapGesture {
            controlsVisible.toggle()
            if controlsVisible { scheduleHide() }
        }
    }

    @ViewBuilder
    private var qualityMenu: some View {
        if qualities.isEmpty {
            EmptyView()
        } else {
            Menu {
                ForEach(qualities, id: \.self) { qn in
                    Button {
                        switchQuality(qn)
                    } label: {
                        if qn == selectedQn {
                            Label(qualityLabel(qn), systemImage: "checkmark")
                        } else {
                            Text(qualityLabel(qn))
                        }
                    }
                }
            } label: {
                HStack(spacing: 4) {
                    Text(qualityLabel(selectedQn))
                    Image(systemName: "chevron.up.chevron.down")
                        .font(.caption2)
                }
                .font(.footnote.weight(.semibold))
                .foregroundColor(.white)
                .padding(.horizontal, 10)
                .padding(.vertical, 6)
                .background(.black.opacity(0.35), in: Capsule())
            }
            .disabled(loadingStream)
        }
    }

    private func errorOverlay(_ text: String) -> some View {
        VStack(spacing: 12) {
            Text("播放失败")
                .font(.headline)
                .foregroundColor(.white)
            Text(text)
                .font(.footnote)
                .foregroundColor(.white.opacity(0.8))
                .multilineTextAlignment(.center)
                .padding(.horizontal, 16)
            HStack(spacing: 12) {
                Button("重试") {
                    errorText = nil
                    loadStream(qn: selectedQn, resumeAt: currentTime)
                }
                .buttonStyle(.borderedProminent)
                Button("返回") { dismiss() }
                    .buttonStyle(.bordered)
            }
        }
        .padding(20)
        .background(.black.opacity(0.78), in: RoundedRectangle(cornerRadius: 14))
        .padding(.horizontal, 28)
    }

    // MARK: lifecycle

    private func start() {
        loadStream(qn: selectedQn, resumeAt: 0)
        sessionTask = Task {
            if let list = try? await BiliAPI.shared.danmaku(cid: cid, duration: Int(duration)) {
                await MainActor.run {
                    danmaku = list.sorted { $0.time < $1.time }
                    if lastTick < 0 { lastTick = currentTime }
                    realignCursor(to: currentTime)
                }
            }
        }
        scheduleHide()
    }

    private func cleanup() {
        sessionTask?.cancel()
        hideTask?.cancel()
        if let observer = timeObserver, let player {
            player.removeTimeObserver(observer)
        }
        timeObserver = nil
        statusObserver?.invalidate()
        statusObserver = nil
        player?.pause()
        player = nil
        loader = nil
    }

    private func loadStream(qn: Int32, resumeAt: Double) {
        loadingStream = true
        errorText = nil
        Task {
            do {
                let result = try await BiliAPI.shared.playUrlMuxed(bvid: bvid, cid: cid, qn: qn)
                await MainActor.run {
                    loadingStream = false
                    qualities = result.qualities
                    selectedQn = result.quality
                    attach(result, resumeAt: resumeAt)
                }
            } catch {
                await MainActor.run {
                    loadingStream = false
                    errorText = error.localizedDescription
                }
            }
        }
    }

    private func switchQuality(_ qn: Int32) {
        guard qn != selectedQn, !loadingStream else { return }
        scheduleHide()
        loadStream(qn: qn, resumeAt: currentTime)
    }

    private func attach(_ result: PlayUrlResult, resumeAt: Double) {
        guard let remote = URL(string: result.videoUrl),
              var comps = URLComponents(url: remote, resolvingAgainstBaseURL: false) else {
            errorText = "播放地址无效"
            return
        }
        comps.scheme = "bilistream"
        guard let localURL = comps.url else {
            errorText = "播放地址无效"
            return
        }

        let queue = DispatchQueue(label: "com.bilidesk.resource-loader")
        let delegate = StreamLoader(upstream: remote, headers: BiliHTTP.streamHeaders(), queue: queue)
        let asset = AVURLAsset(url: localURL)
        asset.resourceLoader.setDelegate(delegate, queue: queue)
        let item = AVPlayerItem(asset: asset)

        let serverDuration = result.durationMs > 0 ? Double(result.durationMs) / 1000.0 : 0
        totalDuration = serverDuration > 0 ? serverDuration : Double(duration)
        isReady = false
        errorText = nil

        statusObserver?.invalidate()
        statusObserver = item.observe(\.status, options: [.new]) { observed, _ in
            DispatchQueue.main.async {
                switch observed.status {
                case .readyToPlay:
                    isReady = true
                    let itemDuration = observed.duration.seconds
                    if itemDuration.isFinite && itemDuration > 0 {
                        totalDuration = itemDuration
                    }
                    if resumeAt > 0.3 {
                        player?.seek(
                            to: CMTime(seconds: resumeAt, preferredTimescale: 600),
                            toleranceBefore: .zero,
                            toleranceAfter: .zero
                        )
                    }
                case .failed:
                    loadingStream = false
                    errorText = observed.error?.localizedDescription ?? "无法加载视频流"
                default:
                    break
                }
            }
        }

        if let player {
            player.replaceCurrentItem(with: item)
            player.play()
            isPlaying = true
        } else {
            let newPlayer = AVPlayer(playerItem: item)
            newPlayer.automaticallyWaitsToMinimizeStalling = true
            player = newPlayer
            isPlaying = true
            let observer = newPlayer.addPeriodicTimeObserver(
                forInterval: CMTime(seconds: 0.1, preferredTimescale: 600),
                queue: .main
            ) { time in
                let t = time.seconds
                guard t.isFinite else { return }
                currentTime = t
                if !isScrubbing { seekTarget = t }
                isPlaying = player?.timeControlStatus == .playing
                tick(at: t)
            }
            timeObserver = observer
            newPlayer.play()
        }
        loader = delegate
        flights = []
        lastTick = resumeAt
        laneFree = Array(repeating: 0, count: laneCount)
        realignCursor(to: resumeAt)
        scheduleHide()
    }

    private func togglePlay() {
        guard let player else { return }
        if player.timeControlStatus == .playing {
            player.pause()
            isPlaying = false
        } else {
            player.play()
            isPlaying = true
        }
        scheduleHide()
    }

    private func scheduleHide() {
        hideTask?.cancel()
        hideTask = Task {
            try? await Task.sleep(nanoseconds: 4_000_000_000)
            if Task.isCancelled { return }
            await MainActor.run {
                if isPlaying && !isScrubbing && errorText == nil {
                    controlsVisible = false
                }
            }
        }
    }

    // MARK: danmaku engine

    private func realignCursor(to time: Double) {
        guard !danmaku.isEmpty else {
            cursor = 0
            return
        }
        cursor = danmaku.firstIndex { $0.time > time } ?? danmaku.count
    }

    private func tick(at time: Double) {
        if !flights.isEmpty {
            flights.removeAll { time > $0.start + $0.duration + 0.25 || time < $0.start - 0.5 }
        }
        if lastTick < 0 || time < lastTick - 0.5 || time > lastTick + 2.0 {
            lastTick = time
            flights = []
            realignCursor(to: time)
            return
        }
        lastTick = time
        guard showDanmaku, !danmaku.isEmpty else { return }
        while cursor < danmaku.count && danmaku[cursor].time <= time {
            let item = danmaku[cursor]
            cursor += 1
            if time - item.time > 1.5 { continue }
            spawn(item, now: time)
        }
    }

    private func spawn(_ item: RawDanmaku, now: Double) {
        guard flights.count < 50 else { return }
        let text = item.text.trimmingCharacters(in: .whitespacesAndNewlines)
        guard !text.isEmpty else { return }
        let mode: Int32 = (item.mode == 4 || item.mode == 5) ? item.mode : 1
        let width = CGFloat(text.count) * 15.5 + 12
        let lane: Int
        if mode == 4 || mode == 5 {
            lane = nextStaticLane % laneCount
            nextStaticLane += 1
        } else {
            var picked = -1
            for index in 0..<laneCount where laneFree[index] <= now {
                picked = index
                break
            }
            if picked < 0 {
                picked = nextLane % laneCount
                nextLane += 1
            }
            lane = picked
            if laneFree.indices.contains(lane) {
                laneFree[lane] = now + 1.8
            }
        }
        let seconds = mode == 1 ? 8.0 : 4.0
        flights.append(
            DanmakuFlight(
                text: text,
                color: colorFrom(item.color),
                mode: mode,
                lane: lane,
                start: now,
                duration: seconds,
                width: width
            )
        )
    }

    private func colorFrom(_ value: UInt32) -> Color {
        let r = Double((value >> 16) & 0xFF) / 255.0
        let g = Double((value >> 8) & 0xFF) / 255.0
        let b = Double(value & 0xFF) / 255.0
        return Color(red: r, green: g, blue: b)
    }

    private func qualityLabel(_ qn: Int32) -> String {
        BilideskNative.shared.qualityLabel(qn) ?? "\(qn)P"
    }

    private func timeString(_ seconds: Double) -> String {
        guard seconds.isFinite, seconds >= 0 else { return "0:00" }
        let total = Int(seconds)
        let h = total / 3600
        let m = (total % 3600) / 60
        let s = total % 60
        if h > 0 { return String(format: "%d:%02d:%02d", h, m, s) }
        return String(format: "%d:%02d", m, s)
    }
}
