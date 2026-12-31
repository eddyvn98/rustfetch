(function () {
    "use strict";

    console.log("[RustFetch] Multi-Quality Helper Injected into:", window.location.href);

    const RUSTFETCH_LOCAL_PORT = 8765;
    const trackedPairs = [];

    // Extract captured streams from browser network performance entries
    function findCapturedStreams() {
        const streams = [];
        try {
            const resources = performance.getEntriesByType("resource");
            for (let i = resources.length - 1; i >= 0; i--) {
                const name = resources[i].name;
                if ((name.includes(".m3u8") || name.includes("/playlist") || name.includes("/hls/")) && !streams.includes(name)) {
                    streams.push(name);
                }
            }
            for (let i = resources.length - 1; i >= 0; i--) {
                const name = resources[i].name;
                if (name.includes(".mp4") && !name.includes("preview") && !name.includes("thumb") && !streams.includes(name)) {
                    streams.push(name);
                }
            }
        } catch (_) {}
        return streams;
    }

    // Parse HLS Master Playlist variants (RESOLUTION & BANDWIDTH) with Size Estimation
    async function parseM3U8Variants(masterUrl, videoDuration) {
        try {
            const resp = await fetch(masterUrl, { mode: "cors", credentials: "omit" });
            if (!resp.ok) return null;
            const text = await resp.text();
            if (!text.includes("#EXT-X-STREAM-INF")) return null;

            const lines = text.split("\n").map(l => l.trim()).filter(Boolean);
            const variants = [];

            for (let i = 0; i < lines.length; i++) {
                if (lines[i].startsWith("#EXT-X-STREAM-INF")) {
                    const inf = lines[i];
                    const nextLine = lines[i + 1];
                    if (nextLine && !nextLine.startsWith("#")) {
                        const resMatch = inf.match(/RESOLUTION=(\d+x\d+)/i);
                        const bwMatch = inf.match(/BANDWIDTH=(\d+)/i);
                        const res = resMatch ? resMatch[1] : "";
                        const bw = bwMatch ? parseInt(bwMatch[1], 10) : 0;
                        const height = res ? res.split("x")[1] : "";
                        const quality = height ? `${height}p` : "Auto";
                        const fullUrl = new URL(nextLine, masterUrl).href;

                        let estSizeStr = "";
                        if (videoDuration && videoDuration > 0 && bw > 0) {
                            const estBytes = (videoDuration * bw) / 8;
                            if (estBytes > 1024 * 1024 * 1024) {
                                estSizeStr = ` (~${(estBytes / (1024 * 1024 * 1024)).toFixed(1)} GB)`;
                            } else {
                                estSizeStr = ` (~${Math.round(estBytes / (1024 * 1024))} MB)`;
                            }
                        }

                        variants.push({
                            label: `${quality} (${res || "HLS"})${estSizeStr}`,
                            quality: quality,
                            format_type: "mp4",
                            url: fullUrl,
                            badge: quality
                        });
                    }
                }
            }

            variants.sort((a, b) => {
                const hA = parseInt(a.quality) || 0;
                const hB = parseInt(b.quality) || 0;
                return hB - hA;
            });

            return variants.length > 0 ? variants : null;
        } catch (_) {
            return null;
        }
    }

    // Discover all available qualities for this video/page
    async function resolveQualities(video) {
        const duration = (video && video.duration && !isNaN(video.duration) && video.duration > 0) ? video.duration : 0;

        // 1. YouTube specialized qualities
        if (window.location.hostname.includes("youtube.com")) {
            return [
                { label: "1080p Full HD (MP4)", quality: "1080p", format_type: "mp4", url: window.location.href, badge: "1080p" },
                { label: "720p HD (MP4)", quality: "720p", format_type: "mp4", url: window.location.href, badge: "720p" },
                { label: "1080p (WebM / VP9)", quality: "1080p", format_type: "webm", url: window.location.href, badge: "WebM" },
                { label: "480p SD (MP4)", quality: "480p", format_type: "mp4", url: window.location.href, badge: "480p" },
                { label: "Chỉ tải âm thanh (Audio M4A)", quality: "audio", format_type: "m4a", url: window.location.href, badge: "Audio" }
            ];
        }

        // 2. HLS Stream Playlist parsing
        const streams = findCapturedStreams();
        const m3u8Stream = streams.find(s => s.includes(".m3u8") || s.includes("/hls/"));
        if (m3u8Stream) {
            const variants = await parseM3U8Variants(m3u8Stream, duration);
            if (variants && variants.length > 0) {
                return variants;
            }
            // Single variant HLS
            return [
                { label: "Bản gốc HLS Stream (MP4)", quality: "Original", format_type: "mp4", url: m3u8Stream, badge: "Gốc" }
            ];
        }

        // 3. Direct MP4 or video source
        const directMp4 = streams.find(s => s.includes(".mp4"));
        const candidateUrl = directMp4 || (video.currentSrc && video.currentSrc.startsWith("http") ? video.currentSrc : null) || (video.src && video.src.startsWith("http") ? video.src : null);
        if (candidateUrl) {
            return [
                { label: "Tải video trực tiếp (MP4)", quality: "Direct", format_type: "mp4", url: candidateUrl, badge: "MP4" }
            ];
        }

        // Fallback: whole page
        return [
            { label: "Tải video từ trang web", quality: "Best", format_type: "mp4", url: window.location.href, badge: "Auto" }
        ];
    }

    // Send download payload to RustFetch local manager (with Cookie & Referer Forwarding)
    async function triggerDownload(item, textSpan, barMain) {
        textSpan.textContent = `⏳ Đang gửi [${item.quality}]...`;

        const payload = {
            url: item.url,
            quality: item.quality,
            format_type: item.format_type,
            page_url: window.location.href,
            title: document.title || "video_download",
            referer: window.location.href,
            cookies: document.cookie || ""
        };

        try {
            const resp = await fetch(`http://127.0.0.1:${RUSTFETCH_LOCAL_PORT}/add_download`, {
                method: "POST",
                headers: { "Content-Type": "application/json" },
                body: JSON.stringify(payload),
                mode: "cors"
            });

            if (resp.ok) {
                barMain.classList.add("downloading");
                textSpan.textContent = `✅ Đang tải [${item.quality}]`;
                setTimeout(() => {
                    barMain.classList.remove("downloading");
                    textSpan.textContent = "Tải video bằng RustFetch";
                }, 3000);
            } else {
                throw new Error("Server non-200");
            }
        } catch (_) {
            textSpan.textContent = "❌ Mở app RustFetch trên Desktop!";
            setTimeout(() => {
                textSpan.textContent = "Tải video bằng RustFetch";
            }, 3000);
        }
    }

    function createFloatingBar(video) {
        if (trackedPairs.some(p => p.video === video)) return;

        const container = document.createElement("div");
        container.className = "rf-container";

        const barMain = document.createElement("div");
        barMain.className = "rf-bar-main";

        const btnAction = document.createElement("div");
        btnAction.className = "rf-btn-action";
        btnAction.innerHTML = '<span style="margin-right:6px">📥</span><span class="rf-text">Tải video bằng RustFetch</span>';

        const btnArrow = document.createElement("div");
        btnArrow.className = "rf-btn-arrow";
        btnArrow.innerHTML = '▼';

        barMain.appendChild(btnAction);
        barMain.appendChild(btnArrow);

        const dropdown = document.createElement("div");
        dropdown.className = "rf-dropdown-menu";
        dropdown.innerHTML = '<div class="rf-dropdown-header">⚡ Chọn chất lượng video:</div>';

        container.appendChild(barMain);
        container.appendChild(dropdown);
        (document.body || document.documentElement).appendChild(container);

        function updatePosition() {
            if (!video.isConnected) {
                container.style.display = "none";
                return;
            }
            const rect = video.getBoundingClientRect();
            if (rect.width < 60 || rect.height < 60 || rect.bottom <= 0 || rect.top >= window.innerHeight) {
                container.style.display = "none";
                return;
            }
            container.style.display = "block";
            const topPos = Math.max(10, rect.top + 12);
            const leftPos = Math.max(10, rect.right - barMain.offsetWidth - 16);
            container.style.top = `${topPos}px`;
            container.style.left = `${leftPos}px`;
        }

        trackedPairs.push({ video, container, updatePosition });

        let cachedQualities = null;

        // Render dropdown items on opening
        async function openDropdown() {
            dropdown.innerHTML = '<div class="rf-dropdown-header">⚡ Đang quét chất lượng video...</div>';
            dropdown.classList.add("visible");
            btnArrow.classList.add("open");

            if (!cachedQualities) {
                cachedQualities = await resolveQualities(video);
            }

            dropdown.innerHTML = '<div class="rf-dropdown-header">⚡ Chọn chất lượng video:</div>';
            for (const item of cachedQualities) {
                const itemEl = document.createElement("div");
                itemEl.className = "rf-dropdown-item";

                const badgeClass = item.quality.includes("1080") ? "rf-badge-1080p" :
                                   item.quality.includes("720") ? "rf-badge-720p" :
                                   item.quality.includes("audio") ? "rf-badge-audio" : "rf-badge-480p";

                itemEl.innerHTML = `
                    <div class="rf-item-left">
                        <span>🎬</span>
                        <span>${item.label}</span>
                    </div>
                    <span class="rf-badge ${badgeClass}">${item.badge}</span>
                `;

                itemEl.addEventListener("click", (e) => {
                    e.stopPropagation();
                    dropdown.classList.remove("visible");
                    btnArrow.classList.remove("open");
                    const textSpan = btnAction.querySelector(".rf-text");
                    triggerDownload(item, textSpan, barMain);
                });

                dropdown.appendChild(itemEl);
            }
        }

        function closeDropdown() {
            dropdown.classList.remove("visible");
            btnArrow.classList.remove("open");
        }

        // Toggle arrow dropdown
        btnArrow.addEventListener("click", (e) => {
            e.stopPropagation();
            if (dropdown.classList.contains("visible")) {
                closeDropdown();
            } else {
                openDropdown();
            }
        });

        // 1-Click main button: downloads the best available quality directly
        btnAction.addEventListener("click", async (e) => {
            e.stopPropagation();
            closeDropdown();
            if (!cachedQualities) {
                cachedQualities = await resolveQualities(video);
            }
            const best = cachedQualities[0];
            const textSpan = btnAction.querySelector(".rf-text");
            triggerDownload(best, textSpan, barMain);
        });

        // Close dropdown when clicking outside
        document.addEventListener("click", () => closeDropdown());

        video.addEventListener("play", updatePosition);
        video.addEventListener("playing", updatePosition);
        video.addEventListener("timeupdate", updatePosition);
        video.addEventListener("loadedmetadata", updatePosition);

        updatePosition();
    }

    function scanAllVideos() {
        document.querySelectorAll("video").forEach(createFloatingBar);

        document.querySelectorAll("iframe").forEach(iframe => {
            try {
                const innerDoc = iframe.contentDocument || iframe.contentWindow?.document;
                if (innerDoc) {
                    innerDoc.querySelectorAll("video").forEach(createFloatingBar);
                }
            } catch (_) {}
        });

        trackedPairs.forEach(pair => pair.updatePosition());
    }

    window.addEventListener("scroll", () => trackedPairs.forEach(p => p.updatePosition()), { passive: true });
    window.addEventListener("resize", () => trackedPairs.forEach(p => p.updatePosition()), { passive: true });
    window.addEventListener("yt-navigate-finish", scanAllVideos);
    window.addEventListener("spfdone", scanAllVideos);

    setInterval(scanAllVideos, 800);

    const observer = new MutationObserver(scanAllVideos);
    observer.observe(document.documentElement, { childList: true, subtree: true });

    scanAllVideos();
})();
