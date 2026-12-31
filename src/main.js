// RustFetch - Frontend Controller
const { invoke } = window.__TAURI__.core;
const { listen } = window.__TAURI__.event;

let tasks = [];
let currentFilter = "all";
const speedHistory = new Array(20).fill(0);

// DOM Elements
const taskListEl = document.getElementById("task-list");
const speedCanvas = document.getElementById("speed-canvas");
const ctx = speedCanvas.getContext("2d");
const globalSpeedEl = document.getElementById("global-speed");
const speedLimitSelect = document.getElementById("speed-limit-select");
const addModal = document.getElementById("add-modal");
const btnAddModal = document.getElementById("btn-add-modal");
const modalCloseBtn = document.getElementById("modal-close-btn");
const modalCancelBtn = document.getElementById("modal-cancel-btn");
const modalSubmitBtn = document.getElementById("modal-submit-btn");
const inputUrl = document.getElementById("input-url");
const inputTitle = document.getElementById("input-title");

function formatBytes(bytes) {
  if (!bytes || bytes <= 0) return "0 B";
  if (bytes < 1024) return bytes + " B";
  if (bytes < 1024 * 1024) return (bytes / 1024).toFixed(1) + " KB";
  if (bytes < 1024 * 1024 * 1024) return (bytes / (1024 * 1024)).toFixed(2) + " MB";
  return (bytes / (1024 * 1024 * 1024)).toFixed(2) + " GB";
}

function drawSpeedWave(currentSpeed) {
  speedHistory.push(currentSpeed);
  speedHistory.shift();

  ctx.clearRect(0, 0, speedCanvas.width, speedCanvas.height);
  const max = Math.max(...speedHistory, 1024 * 100);
  const w = speedCanvas.width;
  const h = speedCanvas.height;

  ctx.beginPath();
  ctx.moveTo(0, h);
  for (let i = 0; i < speedHistory.length; i++) {
    const x = (i / (speedHistory.length - 1)) * w;
    const y = h - (speedHistory[i] / max) * (h - 4);
    ctx.lineTo(x, y);
  }
  ctx.strokeStyle = "#06b6d4";
  ctx.lineWidth = 1.5;
  ctx.stroke();

  ctx.lineTo(w, h);
  ctx.lineTo(0, h);
  ctx.fillStyle = "rgba(6, 182, 212, 0.15)";
  ctx.fill();
}

function updateGlobalStats() {
  const activeDownloads = tasks.filter(t => t.status === "Downloading");
  const totalSpeed = activeDownloads.reduce((acc, t) => acc + (t.speed_bps || 0), 0);
  globalSpeedEl.textContent = formatBytes(totalSpeed) + "/s";
  drawSpeedWave(totalSpeed);

  document.getElementById("count-all").textContent = tasks.length;
  document.getElementById("count-downloading").textContent = activeDownloads.length;
  document.getElementById("count-completed").textContent = tasks.filter(t => t.status === "Completed").length;
}

function renderTasks() {
  taskListEl.innerHTML = "";

  let filtered = tasks;
  if (currentFilter === "downloading") {
    filtered = tasks.filter(t => t.status === "Downloading");
  } else if (currentFilter === "completed") {
    filtered = tasks.filter(t => t.status === "Completed");
  } else if (currentFilter.startsWith("cat-")) {
    const cat = currentFilter.replace("cat-", "").toLowerCase();
    filtered = tasks.filter(t => t.category.toLowerCase() === cat);
  }

  if (filtered.length === 0) {
    taskListEl.innerHTML = `
      <div class="empty-state">
        <svg viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="1.5">
          <circle cx="12" cy="12" r="10"/><path d="M8 12h8"/>
        </svg>
        <h3>Chưa có tệp nào ở mục này</h3>
        <p>Bấm "+ Thêm liên kết" hoặc bấm nút nổi trực tiếp trên video trình duyệt Firefox để tải về.</p>
      </div>
    `;
    return;
  }

  filtered.forEach(task => {
    const card = document.createElement("div");
    card.className = "task-card";
    card.id = `task-${task.id}`;

    let badgeClass = "badge-video";
    let badgeLabel = task.category;
    if (task.category === "Music") badgeClass = "badge-music";
    if (task.category === "Documents") badgeClass = "badge-doc";
    if (task.category === "Programs") badgeClass = "badge-prog";
    if (task.category === "Compressed") badgeClass = "badge-comp";
    if (task.quality) badgeLabel = task.quality;

    const progressPct = ((task.progress || 0) * 100).toFixed(1);

    let actionButtons = "";
    if (task.status === "Downloading") {
      actionButtons = `
        <button class="action-btn" onclick="pauseTask('${task.id}')">
          <svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><rect x="6" y="4" width="4" height="16"/><rect x="14" y="4" width="4" height="16"/></svg>
          Tạm dừng
        </button>
      `;
    } else if (task.status === "Paused" || task.status === "Queued" || task.status === "Error") {
      actionButtons = `
        <button class="action-btn primary" onclick="resumeTask('${task.id}')">
          <svg width="12" height="12" viewBox="0 0 24 24" fill="currentColor"><polygon points="5 3 19 12 5 21 5 3"/></svg>
          ${task.status === "Paused" ? "Tiếp tục" : "Tải ngay"}
        </button>
      `;
    } else if (task.status === "Completed") {
      actionButtons = `
        <button class="action-btn primary" onclick="openFile('${task.id}')">
          <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polygon points="5 3 19 12 5 21 5 3"/></svg>
          Mở tệp
        </button>
        <button class="action-btn" onclick="openFolder('${task.id}')">
          <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M22 19a2 2 0 0 1-2 2H4a2 2 0 0 1-2-2V5a2 2 0 0 1 2-2h5l2 3h9a2 2 0 0 1 2 2z"/></svg>
          Thư mục
        </button>
      `;
    }

    actionButtons += `
      <button class="action-btn danger" onclick="deleteTask('${task.id}')">
        <svg width="12" height="12" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><polyline points="3 6 5 6 21 6"/><path d="M19 6v14a2 2 0 0 1-2 2H7a2 2 0 0 1-2-2V6m3 0V4a2 2 0 0 1 2-2h4a2 2 0 0 1 2 2v2"/></svg>
      </button>
    `;

    card.innerHTML = `
      <div class="card-top">
        <div class="card-title-group">
          <div class="category-icon">
            <svg width="16" height="16" viewBox="0 0 24 24" fill="none" stroke="currentColor" stroke-width="2"><path d="M14 2H6a2 2 0 0 0-2 2v16a2 2 0 0 0 2 2h12a2 2 0 0 0 2-2V8z"/><polyline points="14 2 14 8 20 8"/></svg>
          </div>
          <span class="badge ${badgeClass}">${badgeLabel}</span>
          <div class="card-title-text" title="${task.title}">${task.title}</div>
        </div>
      </div>

      <div class="card-prog-track">
        <div class="card-prog-fill" style="width: ${progressPct}%"></div>
      </div>

      <div class="card-bottom">
        <div class="card-stats">
          <span>${formatBytes(task.downloaded_bytes)} / ${task.total_bytes ? formatBytes(task.total_bytes) : "Không rõ"}</span>
          <span><strong>${progressPct}%</strong></span>
          ${task.status === "Downloading" ? `<span>⚡ ${formatBytes(task.speed_bps)}/s</span>` : `<span>${task.status_phase}</span>`}
        </div>
        <div class="card-actions">
          ${actionButtons}
        </div>
      </div>
    `;

    taskListEl.appendChild(card);
  });
}

// Global Actions
window.pauseTask = async (id) => {
  await invoke("pause_task", { taskId: id });
  const t = tasks.find(x => x.id === id);
  if (t) { t.status = "Paused"; t.status_phase = "⏸ Đã tạm dừng"; }
  renderTasks();
  updateGlobalStats();
};

window.resumeTask = async (id) => {
  await invoke("resume_task", { taskId: id });
  const t = tasks.find(x => x.id === id);
  if (t) { t.status = "Downloading"; t.status_phase = "⚡ Đang tải..."; }
  renderTasks();
  updateGlobalStats();
};

window.deleteTask = async (id) => {
  await invoke("delete_task", { taskId: id });
  tasks = tasks.filter(x => x.id !== id);
  renderTasks();
  updateGlobalStats();
};

window.openFile = async (id) => {
  await invoke("open_file", { taskId: id });
};

window.openFolder = async (id) => {
  await invoke("open_folder", { taskId: id });
};

// Setup Listeners
async function init() {
  tasks = await invoke("get_tasks");
  renderTasks();
  updateGlobalStats();

  listen("download-progress", (event) => {
    const data = event.payload;
    const task = tasks.find(t => t.id === data.id);
    if (task) {
      task.downloaded_bytes = data.downloaded_bytes;
      task.total_bytes = data.total_bytes;
      task.speed_bps = data.speed_bps;
      task.progress = data.progress;
      task.status = "Downloading";

      const card = document.getElementById(`task-${data.id}`);
      if (card) {
        const fill = card.querySelector(".card-prog-fill");
        if (fill) fill.style.width = (data.progress * 100).toFixed(1) + "%";

        const stats = card.querySelector(".card-stats");
        if (stats) {
          stats.innerHTML = `
            <span>${formatBytes(data.downloaded_bytes)} / ${formatBytes(data.total_bytes)}</span>
            <span><strong>${(data.progress * 100).toFixed(1)}%</strong></span>
            <span>⚡ ${formatBytes(data.speed_bps)}/s</span>
          `;
        }
      }
      updateGlobalStats();
    }
  });

  listen("task-completed", (event) => {
    const data = event.payload;
    const task = tasks.find(t => t.id === data.id);
    if (task) {
      task.status = "Completed";
      task.status_phase = "✅ Hoàn tất";
      task.progress = 1.0;
      task.speed_bps = 0;
      renderTasks();
      updateGlobalStats();
    }
  });

  listen("new-incoming-download", async (event) => {
    const p = event.payload;
    const created = await invoke("add_task", {
      url: p.url,
      title: p.title || null,
      quality: p.quality || null,
      formatType: p.format_type || null,
      referer: p.referer || null,
      cookies: p.cookies || null
    });
    tasks.unshift(created);
    renderTasks();
    updateGlobalStats();
  });
}

// Navigation & Filters
document.querySelectorAll(".nav-item").forEach(item => {
  item.addEventListener("click", () => {
    document.querySelectorAll(".nav-item").forEach(i => i.classList.remove("active"));
    item.classList.add("active");
    currentFilter = item.getAttribute("data-filter");
    document.getElementById("view-title").textContent = item.querySelector("span").textContent;
    renderTasks();
  });
});

// Speed Limiter
speedLimitSelect.addEventListener("change", async (e) => {
  const bps = parseInt(e.target.value, 10);
  await invoke("set_speed_limit", { maxBps: bps });
});

// Modal Events
btnAddModal.addEventListener("click", () => {
  addModal.classList.add("open");
  inputUrl.focus();
});

function closeModal() {
  addModal.classList.remove("open");
  inputUrl.value = "";
  inputTitle.value = "";
}

modalCloseBtn.addEventListener("click", closeModal);
modalCancelBtn.addEventListener("click", closeModal);

modalSubmitBtn.addEventListener("click", async () => {
  const url = inputUrl.value.trim();
  const title = inputTitle.value.trim();
  if (url) {
    closeModal();
    const task = await invoke("add_task", {
      url,
      title: title || null,
      quality: null,
      formatType: null,
      referer: null,
      cookies: null
    });
    tasks.unshift(task);
    renderTasks();
    updateGlobalStats();
  }
});

init();
setInterval(updateGlobalStats, 500);
