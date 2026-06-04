// Main application logic for Local Subtitle Generator
// Uses Tauri IPC to communicate with Rust backend

let invoke, listen, save, open, ask, message;

// ============================================
// State
// ============================================
const state = {
  filePath: null,
  fileName: null,
  fileSource: 'file', // 'file' or 'youtube'
  selectedModel: null,
  language: 'auto',
  engine: 'whisper',
  mode: 'sentence',
  customRules: [],
  segments: [],
  isGenerating: false,
  youtubeSubtitles: null, // cached YT subtitles when found
  showTimestamps: true, // toggle for transcript view
  enableAlignment: false,
};

// ============================================
// DOM References
// ============================================
const $ = (sel) => document.querySelector(sel);
const $$ = (sel) => document.querySelectorAll(sel);

let dom = {};

function initDom() {
  dom = {
    setupBanner: $('#setup-banner'),
    mainGrid: $('#main-grid'),
    // Input tabs
    tabFile: $('#tab-file'),
    tabYoutube: $('#tab-youtube'),
    inputFile: $('#input-file'),
    inputYoutube: $('#input-youtube'),
    // Dropzone
    dropzone: $('#dropzone'),
    fileInfo: $('#file-info'),
    fileName: $('#file-name'),
    fileSize: $('#file-size'),
    btnClearFile: $('#btn-clear-file'),
    youtubeAssets: $('#youtube-assets'),
    btnDownloadVideo: $('#btn-download-video'),
    btnOpenDownloads: $('#btn-open-downloads'),
    // YouTube
    youtubeUrl: $('#youtube-url'),
    ytSubsChoice: $('#yt-subs-choice'),
    btnUseYtSubs: $('#btn-use-yt-subs'),
    btnUseWhisper: $('#btn-use-whisper'),
    btnFetchYoutube: $('#btn-fetch-youtube'),
    // Settings
    selectModel: $('#select-model'),
    selectLanguage: $('#select-language'),
    selectEngine: $('#select-engine'),
    modeSentence: $('#mode-sentence'),
    modeWord: $('#mode-word'),
    modeCustom: $('#mode-custom'),
    customRulesSection: $('#custom-rules-section'),
    enableAlignment: $('#enable-alignment'),
    btnAddRule: $('#btn-add-rule'),
    rulesContainer: $('#rules-container'),
    // Generate
    btnGenerate: $('#btn-generate'),
    // Progress
    progressSection: $('#progress-section'),
    progressFill: $('#progress-fill'),
    progressStage: $('#progress-stage'),
    progressPercent: $('#progress-percent'),
    progressMessage: $('#progress-message'),
    // Preview
    previewSection: $('#preview-section'),
    previewList: $('#preview-list'),
    segmentCount: $('#segment-count'),
    btnCopyTranscript: $('#btn-copy-transcript'),
    btnToggleTimestamps: $('#btn-toggle-timestamps'),
    // Export
    exportSection: $('#export-section'),
    // Model modal
    modelModal: $('#model-modal'),
    btnOpenModels: $('#btn-open-models'),
    btnCloseModal: $('#btn-close-modal'),
    btnImportModel: $('#btn-import-model'),
    modelList: $('#model-list'),
    // Help modal
    helpModal: $('#help-modal'),
    btnOpenHelp: $('#btn-open-help'),
    btnCloseHelp: $('#btn-close-help'),
  };
}

// ============================================
// Initialize
// ============================================
async function init() {
  // Initialize Tauri APIs
  if (window.__TAURI__) {
    invoke = window.__TAURI__.core.invoke;
    listen = window.__TAURI__.event.listen;
    save = window.__TAURI__.dialog.save;
    open = window.__TAURI__.dialog.open;
    ask = window.__TAURI__.dialog.ask;
    message = window.__TAURI__.dialog.message;
  } else {
    console.error('Tauri API not available');
    return;
  }

  initDom();
  await loadModels();
  setupEventListeners();
  setupTauriListeners();

  // Check updates in background (no hard-fail if not configured)
  maybeCheckForUpdates();
}

async function maybeCheckForUpdates() {
  try {
    const update = await invoke('check_update');
    if (!update) return;

    const ok = await ask(
      `Update available: v${update.version}\n\n${update.notes ? update.notes : ''}\n\nInstall now?`,
      { title: 'Update Available', kind: 'info' }
    );
    if (!ok) return;

    await message('Downloading and installing update. The app may restart.', {
      title: 'Updating',
      kind: 'info',
    });

    await invoke('download_and_install_update');
  } catch (err) {
    // Expected if updater is not configured yet (pubkey/endpoints)
    console.warn('Update check skipped/failed:', err);
  }
}

// ============================================
// Model Management
// ============================================
async function loadModels() {
  try {
    const models = await invoke('list_models');
    const downloadedModels = models.filter((m) => m.downloaded);

    // Update model select dropdown
    dom.selectModel.innerHTML = '';
    if (downloadedModels.length === 0) {
      dom.selectModel.innerHTML = '<option value="">No model downloaded</option>';
      dom.setupBanner.classList.remove('hidden');
      state.selectedModel = null;
    } else {
      dom.setupBanner.classList.add('hidden');
      downloadedModels.forEach((m) => {
        const opt = document.createElement('option');
        opt.value = m.name;
        opt.textContent = `${m.name} (${m.size_mb}MB)`;
        dom.selectModel.appendChild(opt);
      });
      state.selectedModel = downloadedModels[0].name;
      maybeSetIndonesianLanguage(state.selectedModel);
    }

    // Update modal model list
    renderModelList(models);
    updateGenerateButton();
  } catch (err) {
    console.error('Failed to load models:', err);
  }
}

function renderModelList(models) {
  dom.modelList.innerHTML = '';
  models.forEach((model) => {
    const item = document.createElement('div');
    item.className = 'model-item';
    item.id = `model-${model.name}`;

    const sizeLabel = model.size_mb >= 1000
      ? `${(model.size_mb / 1000).toFixed(1)} GB`
      : `${model.size_mb} MB`;

    item.innerHTML = `
      <div class="model-info">
        <div class="model-name">${model.name}</div>
        <div class="model-size">${sizeLabel}</div>
        <div class="model-progress hidden" id="progress-${model.name}">
          <div class="model-progress-fill" id="progress-fill-${model.name}" style="width: 0%"></div>
        </div>
      </div>
      <div class="model-status">
        ${
          model.downloaded
            ? `<span class="model-downloaded">✓ Downloaded</span>
               <button class="btn-delete" data-model="${model.name}">Delete</button>`
            : `<button class="btn-download" data-model="${model.name}">Download</button>`
        }
      </div>
    `;
    dom.modelList.appendChild(item);
  });

  // Bind download buttons
  dom.modelList.querySelectorAll('.btn-download').forEach((btn) => {
    btn.addEventListener('click', () => handleDownloadModel(btn.dataset.model));
  });

  // Bind delete buttons
  dom.modelList.querySelectorAll('.btn-delete').forEach((btn) => {
    btn.addEventListener('click', () => handleDeleteModel(btn.dataset.model));
  });
}

async function handleDownloadModel(modelName) {
  const btn = dom.modelList.querySelector(`.btn-download[data-model="${modelName}"]`);
  if (btn) {
    btn.disabled = true;
    btn.textContent = 'Downloading...';
  }

  const progressBar = document.getElementById(`progress-${modelName}`);
  if (progressBar) progressBar.classList.remove('hidden');

  try {
    await invoke('download_model', { modelName });
    await loadModels();
  } catch (err) {
    console.error('Unduhan model gagal:', err);
    alert('Unduhan model gagal: ' + (typeof err === 'string' ? err : JSON.stringify(err)));
    const errorBtn = dom.modelList.querySelector(`#model-${modelName} .btn-download`);
    if (errorBtn) {
      errorBtn.disabled = false;
      errorBtn.textContent = 'Retry';
    }
  }
}

async function handleDeleteModel(modelName) {
  try {
    await invoke('delete_model', { modelName });
    await loadModels();
  } catch (err) {
    console.error('Delete failed:', err);
  }
}

async function handleImportModel() {
  try {
    const selected = await open({
      multiple: false,
      filters: [{ name: 'GGML Model', extensions: ['bin'] }],
    });
    if (!selected) return;
    const filePath = typeof selected === 'string' ? selected : selected.path || selected;
    const name = await invoke('import_model', { filePath });
    await loadModels();
    // Auto-select the freshly imported model.
    if (dom.selectModel.querySelector(`option[value="${name}"]`)) {
      dom.selectModel.value = name;
      state.selectedModel = name;
      maybeSetIndonesianLanguage(name);
      updateGenerateButton();
    }
  } catch (err) {
    console.error('Import model failed:', err);
    alert('Import model gagal: ' + (typeof err === 'string' ? err : JSON.stringify(err)));
  }
}

// Indonesian fine-tuned models are named like "medium-id"; default the language
// to Indonesian when one is selected (user can still override).
function maybeSetIndonesianLanguage(modelName) {
  if (modelName && modelName.endsWith('-id')) {
    state.language = 'id';
    if (dom.selectLanguage) dom.selectLanguage.value = 'id';
  }
}

// ============================================
// Input Tab Switching
// ============================================
function switchTab(tab) {
  dom.tabFile.classList.toggle('active', tab === 'file');
  dom.tabYoutube.classList.toggle('active', tab === 'youtube');
  dom.inputFile.classList.toggle('hidden', tab !== 'file');
  dom.inputYoutube.classList.toggle('hidden', tab !== 'youtube');
  state.fileSource = tab;
}

// ============================================
// File Handling
// ============================================
function handleFileSelect(filePath, fileName, fileSize) {
  state.filePath = filePath;
  state.fileName = fileName;
  state.fileSource = 'file';

  dom.fileName.textContent = fileName;
  dom.fileSize.textContent = fileSize ? formatFileSize(fileSize) : '';
  dom.fileInfo.classList.remove('hidden');
  dom.youtubeAssets?.classList.add('hidden');
  updateGenerateButton();
}

function clearFile() {
  state.filePath = null;
  state.fileName = null;
  dom.fileInfo.classList.add('hidden');
  dom.youtubeAssets?.classList.add('hidden');
  dom.youtubeUrl.value = '';
  updateGenerateButton();
}

function formatFileSize(bytes) {
  if (bytes < 1024) return bytes + ' B';
  if (bytes < 1048576) return (bytes / 1024).toFixed(1) + ' KB';
  if (bytes < 1073741824) return (bytes / 1048576).toFixed(1) + ' MB';
  return (bytes / 1073741824).toFixed(2) + ' GB';
}

// ============================================
// YouTube
// ============================================
async function handleFetchYoutube() {
  const url = dom.youtubeUrl.value.trim();
  if (!url) return;

  // Normalize URL (add https:// if missing)
  let normalizedUrl = url;
  if (!/^https?:\/\//i.test(normalizedUrl)) {
    normalizedUrl = 'https://' + normalizedUrl;
  }

  // Validate URL (accept www, m., music., youtu.be)
  if (!normalizedUrl.match(/^https?:\/\/(?:www\.|m\.|music\.)?(?:youtube\.com|youtu\.be)\//i)) {
    alert('Please enter a valid YouTube URL');
    return;
  }

  dom.youtubeUrl.value = normalizedUrl;
  dom.btnFetchYoutube.disabled = true;
  dom.btnFetchYoutube.innerHTML = '<span class="spinner"></span>';
  
  // Show progress section during fetch
  dom.progressSection.classList.remove('hidden');
  dom.previewSection.classList.add('hidden');
  dom.exportSection.classList.add('hidden');
  dom.ytSubsChoice.classList.add('hidden');
  state.youtubeSubtitles = null;
  updateProgress('fetching', 10, 'Checking for existing subtitles...');

  try {
    // Step 1: Check for existing YouTube subtitles
    const subsResult = await invoke('fetch_youtube_subtitles', {
      url: normalizedUrl,
      language: state.language,
    });
    
    updateProgress('downloading', 30, 'Downloading audio...');

    // Step 2: Download audio
    const result = await invoke('download_youtube_audio', { url: normalizedUrl });
    state.filePath = result.file_path;
    state.fileName = result.title;
    state.fileSource = 'youtube';

    dom.fileName.textContent = result.title;
    dom.fileSize.textContent = 'YouTube Audio';
    dom.fileInfo.classList.remove('hidden');
    dom.fileInfo.querySelector('.file-info-icon').textContent = '▶️';
    dom.youtubeAssets?.classList.remove('hidden');

    // Step 3: If YouTube has existing subtitles, USE THEM AUTOMATICALLY
    if (subsResult.has_subtitles && subsResult.segments.length > 0) {
      updateProgress('complete', 100, `Auto-loaded ${subsResult.segments.length} segments from YouTube`);
      state.segments = subsResult.segments;
      renderPreview(state.segments);
      dom.previewSection.classList.remove('hidden');
      dom.exportSection.classList.remove('hidden');
    } else {
      updateProgress('ready', 100, 'Audio downloaded. Ready to generate subtitles with Whisper.');
    }

    updateGenerateButton();
  } catch (err) {
    updateProgress('error', 0, 'Fetch failed.');
    alert('Failed to fetch YouTube video:\n' + err);
  } finally {
    dom.btnFetchYoutube.disabled = false;
    dom.btnFetchYoutube.textContent = 'Fetch';
  }
}

// Use existing YouTube subtitles directly
function useYoutubeSubtitles() {
  if (!state.youtubeSubtitles) return;

  state.segments = state.youtubeSubtitles;
  dom.ytSubsChoice.classList.add('hidden');

  renderPreview(state.segments);
  dom.previewSection.classList.remove('hidden');
  dom.exportSection.classList.remove('hidden');
  dom.progressSection.classList.remove('hidden');
  updateProgress('complete', 100, `Loaded ${state.segments.length} segments from YouTube subtitles`);
}

// ============================================
// Transcription
// ============================================
async function startTranscription() {
  if (!state.filePath || !state.selectedModel || state.isGenerating) return;

  state.isGenerating = true;
  state.segments = [];
  updateGenerateButton();

  // Show progress
  dom.progressSection.classList.remove('hidden');
  dom.previewSection.classList.add('hidden');
  dom.exportSection.classList.add('hidden');
  updateProgress('preparing', 5, 'Starting...');

  // Prepare generation options
  let backendModeStr = state.mode;
  let backendRules = [];
  
  if (state.mode === 'custom') {
    backendModeStr = 'custom';
    // Validate and parse rules
    const validRules = [];
    for (const r of state.customRules) {
      const startMs = parseTimeToMs(r.start);
      const endMs = parseTimeToMs(r.end);
      if (startMs === null || endMs === null) {
        alert('Invalid time format in custom rules. Use HH:MM:SS');
        return;
      }
      if (startMs >= endMs) {
        alert('Start time must be before end time in custom rules.');
        return;
      }
      validRules.push({
        start_ms: startMs,
        end_ms: endMs,
        mode_str: r.mode
      });
    }
    backendRules = validRules;
  }

  // Generate subtitles
  try {
    const result = await invoke('start_transcription', {
      request: {
        file_path: state.filePath,
        model_name: state.selectedModel,
        language: state.language,
        mode: backendModeStr,
        custom_rules_json: JSON.stringify(backendRules),
        engine: state.engine,
      },
    });

    state.segments = result.segments;

    // Optional alignment pass
    if (state.enableAlignment) {
      try {
        const aligned = await invoke('align_segments', {
          request: {
            file_path: state.filePath,
            language: state.language,
            segments: state.segments,
          },
        });
        if (aligned && Array.isArray(aligned.segments)) {
          state.segments = aligned.segments;
        }
      } catch (alignErr) {
        console.warn('Alignment failed, using raw segments instead:', alignErr);
      }
    }

    renderPreview(state.segments);
    updateProgress('complete', 100, `Done! ${state.segments.length} segments in ${(result.duration_ms / 1000).toFixed(1)}s`);

    // Show preview + export
    dom.previewSection.classList.remove('hidden');
    dom.exportSection.classList.remove('hidden');
  } catch (err) {
    updateProgress('error', 0, `Error: ${err}`);
    console.error('Transcription error:', err);
  } finally {
    state.isGenerating = false;
    updateGenerateButton();
  }
}

function updateProgress(stage, percent, message) {
  dom.progressFill.style.width = `${percent}%`;
  dom.progressStage.textContent = stage;
  dom.progressPercent.textContent = `${percent}%`;
  dom.progressMessage.textContent = message;
}

// ============================================
// Preview
// ============================================
function renderPreview(segments) {
  dom.segmentCount.textContent = `${segments.length} segments`;

  if (segments.length === 0) {
    dom.previewList.innerHTML = '<div class="preview-empty"><p>No segments found</p></div>';
    return;
  }

  dom.previewList.innerHTML = segments
    .map(
      (seg) => `
    <div class="segment-item">
      ${state.showTimestamps ? `<span class="segment-index">${seg.index}</span>` : ''}
      ${state.showTimestamps ? `<span class="segment-time">${formatTimestamp(seg.start_ms)} → ${formatTimestamp(seg.end_ms)}</span>` : ''}
      <span class="segment-text" ${!state.showTimestamps ? 'style="font-size: 14px; padding: 4px 0;"' : ''}>${escapeHtml(seg.text)}</span>
    </div>
  `
    )
    .join('');
}

function formatTimestamp(ms) {
  const totalSecs = Math.floor(ms / 1000);
  const hours = Math.floor(totalSecs / 3600);
  const minutes = Math.floor((totalSecs % 3600) / 60);
  const seconds = totalSecs % 60;
  const millis = ms % 1000;

  if (hours > 0) {
    return `${hours}:${pad(minutes)}:${pad(seconds)}.${pad3(millis)}`;
  }
  return `${pad(minutes)}:${pad(seconds)}.${pad3(millis)}`;
}

function pad(n) { return String(n).padStart(2, '0'); }
function pad3(n) { return String(n).padStart(3, '0'); }
function escapeHtml(text) {
  const div = document.createElement('div');
  div.textContent = text;
  return div.innerHTML;
}

// ============================================
// Export
// ============================================
async function handleExport(format) {
  if (state.segments.length === 0) return;

  const extensions = {
    srt: [{ name: 'SubRip', extensions: ['srt'] }],
    vtt: [{ name: 'WebVTT', extensions: ['vtt'] }],
    ass: [{ name: 'SubStation Alpha', extensions: ['ass'] }],
    txt: [{ name: 'Text File', extensions: ['txt'] }],
  };

  const baseName = state.fileName
    ? state.fileName.replace(/\.[^/.]+$/, '')
    : 'subtitle';

  try {
    const filePath = await save({
      defaultPath: `${baseName}.${format}`,
      filters: extensions[format] || [],
    });

    if (!filePath) return; // Cancelled

    await invoke('export_subtitle', {
      request: {
        segments: state.segments,
        format: format,
        file_path: filePath,
      },
    });

    // Brief success indication on the button
    const btn = document.querySelector(`.btn-export[data-format="${format}"]`);
    if (btn) {
      const originalLabel = btn.querySelector('.export-label').textContent;
      btn.querySelector('.export-label').textContent = '✓ Saved!';
      setTimeout(() => {
        btn.querySelector('.export-label').textContent = originalLabel;
      }, 2000);
    }
  } catch (err) {
    console.error('Kesalahan ekspor:', err);
    alert('Ekspor gagal: ' + err);
  }
}

// ============================================
// UI Updates
// ============================================
function updateGenerateButton() {
  const canGenerate = state.filePath && state.selectedModel && !state.isGenerating;
  dom.btnGenerate.disabled = !canGenerate;

  if (state.isGenerating) {
    dom.btnGenerate.querySelector('.btn-text').textContent = 'Sedang memproses...';
    dom.btnGenerate.querySelector('.btn-icon').textContent = '⏳';
  } else {
    dom.btnGenerate.querySelector('.btn-text').textContent = 'Buat Subtitle';
    dom.btnGenerate.querySelector('.btn-icon').textContent = '🚀';
  }
}

// ============================================
// Event Listeners
// ============================================
function setupEventListeners() {
  // Input tabs
  dom.tabFile.addEventListener('click', () => switchTab('file'));
  dom.tabYoutube.addEventListener('click', () => switchTab('youtube'));

  // Settings
  dom.selectModel.addEventListener('change', (e) => {
    state.selectedModel = e.target.value;
    maybeSetIndonesianLanguage(e.target.value);
    updateGenerateButton();
  });

  dom.btnImportModel?.addEventListener('click', handleImportModel);

  dom.selectEngine?.addEventListener('change', (e) => {
    state.engine = e.target.value || 'whisper';
  });

  dom.selectLanguage.addEventListener('change', (e) => {
    state.language = e.target.value;
  });

  // Subtitle Mode
  const updateModeUI = () => {
    dom.modeSentence.classList.remove('active');
    dom.modeWord.classList.remove('active');
    dom.modeCustom.classList.remove('active');
    dom.customRulesSection.classList.add('hidden');

    if (state.mode === 'sentence') dom.modeSentence.classList.add('active');
    if (state.mode === 'word') dom.modeWord.classList.add('active');
    if (state.mode === 'custom') {
      dom.modeCustom.classList.add('active');
      dom.customRulesSection.classList.remove('hidden');
      if (state.customRules.length === 0) {
        addCustomRule(); // add first empty rule
      }
    }
  };

  dom.modeSentence.addEventListener('click', () => { state.mode = 'sentence'; updateModeUI(); });
  dom.modeWord.addEventListener('click', () => { state.mode = 'word'; updateModeUI(); });
  dom.modeCustom.addEventListener('click', () => { state.mode = 'custom'; updateModeUI(); });

  dom.btnAddRule.addEventListener('click', () => addCustomRule());
  dom.enableAlignment?.addEventListener('change', (e) => {
    state.enableAlignment = !!e.target.checked;
  });
  updateModeUI();

  // Rule Helpers
  function addCustomRule() {
    const rule = {
      id: Date.now().toString(),
      start: '00:00:00',
      end: '00:01:00',
      mode: 'word' // or 'sentence'
    };
    state.customRules.push(rule);
    renderRules();
  }

  function renderRules() {
    dom.rulesContainer.innerHTML = '';
    state.customRules.forEach((rule, idx) => {
      const row = document.createElement('div');
      row.className = 'rule-row';
      row.innerHTML = `
        <input type="text" class="input-text" placeholder="00:00:00" value="${rule.start}" data-rule-id="${rule.id}" data-field="start">
        <span>-</span>
        <input type="text" class="input-text" placeholder="00:01:00" value="${rule.end}" data-rule-id="${rule.id}" data-field="end">
        <select class="select" data-rule-id="${rule.id}" data-field="mode">
          <option value="word" ${rule.mode === 'word' ? 'selected' : ''}>Word</option>
          <option value="sentence" ${rule.mode === 'sentence' ? 'selected' : ''}>Sentence</option>
        </select>
        <button class="btn btn-ghost btn-sm btn-del-rule" data-rule-id="${rule.id}" title="Remove rule">✕</button>
      `;

      // Event listeners for inputs
      row.querySelectorAll('input, select').forEach(el => {
        el.addEventListener('change', (e) => {
          const ruleId = e.target.getAttribute('data-rule-id');
          const field = e.target.getAttribute('data-field');
          const r = state.customRules.find(x => x.id === ruleId);
          if (r) r[field] = e.target.value;
        });
      });

      // Event listener for delete
      row.querySelector('.btn-del-rule').addEventListener('click', (e) => {
        const ruleId = e.target.getAttribute('data-rule-id');
        state.customRules = state.customRules.filter(x => x.id !== ruleId);
        renderRules();
      });

      dom.rulesContainer.appendChild(row);
    });
  }

  // Parse HH:MM:SS or MM:SS to ms
  function parseTimeToMs(str) {
    if (!str) return 0;
    const parts = str.split(':').map(Number);
    let ms = 0;
    if (parts.length === 3) {
      ms = (parts[0] * 3600 + parts[1] * 60 + parts[2]) * 1000;
    } else if (parts.length === 2) {
      ms = (parts[0] * 60 + parts[1]) * 1000;
    } else if (parts.length === 1 && !isNaN(parts[0])) {
      ms = parts[0] * 1000;
    }
    return isNaN(ms) ? null : ms;
  }

  // Generate
  dom.dropzone.addEventListener('dragover', (e) => {
    e.preventDefault();
    dom.dropzone.classList.add('drag-over');
  });

  dom.dropzone.addEventListener('dragleave', () => {
    dom.dropzone.classList.remove('drag-over');
  });

  dom.dropzone.addEventListener('drop', (e) => {
    e.preventDefault();
    dom.dropzone.classList.remove('drag-over');
    const files = e.dataTransfer.files;
    if (files.length > 0) {
      const file = files[0];
      // In Tauri, we need the full path; drag-and-drop gives webkitRelativePath or we use Tauri's API
      // For now, use the path from the drop event
      const path = file.path || file.name;
      handleFileSelect(path, file.name, file.size);
    }
  });

  dom.dropzone.addEventListener('click', async () => {
    try {
      const selected = await open({
        multiple: false,
        filters: [
          {
            name: 'Media Files',
            extensions: ['mp3', 'wav', 'flac', 'mp4', 'mkv', 'avi', 'ogg', 'aac', 'webm', 'm4a'],
          },
        ],
      });
      if (selected) {
        // Tauri 2 open() returns a string path or null
        const filePath = typeof selected === 'string' ? selected : (selected.path || selected);
        const name = String(filePath).split(/[/\\]/).pop();
        handleFileSelect(filePath, name, null);
      }
    } catch (err) {
      console.error('File open error:', err);
    }
  });

  // Clear file
  dom.btnClearFile.addEventListener('click', clearFile);

  // YouTube assets
  dom.btnDownloadVideo?.addEventListener('click', async () => {
    const url = dom.youtubeUrl.value.trim();
    if (!url) return;
    dom.btnDownloadVideo.disabled = true;
    const original = dom.btnDownloadVideo.textContent;
    dom.btnDownloadVideo.textContent = 'Downloading...';
    try {
      await invoke('download_youtube_video', { url });
      dom.btnDownloadVideo.textContent = '✓ Downloaded';
      setTimeout(() => {
        dom.btnDownloadVideo.textContent = original;
      }, 2000);
    } catch (err) {
      console.error('Video download failed:', err);
      alert('Video download failed:\n' + err);
      dom.btnDownloadVideo.textContent = original;
    } finally {
      dom.btnDownloadVideo.disabled = false;
    }
  });

  dom.btnOpenDownloads?.addEventListener('click', async () => {
    try {
      await invoke('open_downloads_folder');
    } catch (err) {
      console.error('Open downloads failed:', err);
    }
  });

  // YouTube
  dom.btnFetchYoutube.addEventListener('click', handleFetchYoutube);
  dom.btnUseYtSubs.addEventListener('click', useYoutubeSubtitles);
  dom.btnUseWhisper.addEventListener('click', () => {
    dom.ytSubsChoice.classList.add('hidden');
    state.youtubeSubtitles = null;
  });
  dom.youtubeUrl.addEventListener('keydown', (e) => {
    if (e.key === 'Enter') handleFetchYoutube();
  });

  // Generate
  dom.btnGenerate.addEventListener('click', startTranscription);

  // Export buttons
  $$('.btn-export').forEach((btn) => {
    btn.addEventListener('click', () => handleExport(btn.dataset.format));
  });

  // Model modal
  function openModelModal() {
    dom.modelModal.classList.remove('hidden');
    loadModels();
  }
  dom.btnOpenModels.addEventListener('click', openModelModal);
  
  const btnManageModels = $('#btn-manage-models');
  if (btnManageModels) {
    btnManageModels.addEventListener('click', openModelModal);
  }

  dom.btnCloseModal.addEventListener('click', () => {
    dom.modelModal.classList.add('hidden');
  });

  dom.modelModal.querySelector('.modal-backdrop').addEventListener('click', () => {
    dom.modelModal.classList.add('hidden');
  });

  // Help modal
  dom.btnOpenHelp?.addEventListener('click', () => {
    dom.helpModal?.classList.remove('hidden');
  });
  dom.btnCloseHelp?.addEventListener('click', () => {
    dom.helpModal?.classList.add('hidden');
  });
  dom.helpModal?.querySelector('.modal-backdrop')?.addEventListener('click', () => {
    dom.helpModal?.classList.add('hidden');
  });

  // ESC to close modal
  document.addEventListener('keydown', (e) => {
    if (e.key === 'Escape' && !dom.modelModal.classList.contains('hidden')) {
      dom.modelModal.classList.add('hidden');
    }
  });

  // Window snap shortcuts (app-level)
  // macOS: Cmd + Option + ArrowLeft/ArrowRight
  // Windows/Linux: Ctrl + Alt + ArrowLeft/ArrowRight
  document.addEventListener('keydown', async (e) => {
    const target = e.target;
    const isTypingTarget =
      target &&
      (target.tagName === 'INPUT' ||
        target.tagName === 'TEXTAREA' ||
        target.isContentEditable);
    if (isTypingTarget) return;

    const isMacCombo = e.metaKey && e.altKey && !e.ctrlKey && !e.shiftKey;
    const isWinCombo = e.ctrlKey && e.altKey && !e.metaKey && !e.shiftKey;
    if (!isMacCombo && !isWinCombo) return;

    if (e.key !== 'ArrowLeft' && e.key !== 'ArrowRight') return;
    e.preventDefault();

    try {
      await invoke('snap_window', { direction: e.key === 'ArrowLeft' ? 'left' : 'right' });
    } catch (err) {
      console.error('Snap window failed:', err);
    }
  });

  // Transcript Toolbar
  dom.btnToggleTimestamps?.addEventListener('click', () => {
    state.showTimestamps = !state.showTimestamps;
    dom.btnToggleTimestamps.innerHTML = state.showTimestamps 
      ? '⏱️ Hide Timestamps' 
      : '⏱️ Show Timestamps';
    if (state.segments && state.segments.length > 0) {
      renderPreview(state.segments);
    }
  });

  dom.btnCopyTranscript?.addEventListener('click', async () => {
    if (!state.segments || state.segments.length === 0) return;
    
    let textToCopy = "";
    if (state.showTimestamps) {
      textToCopy = state.segments.map(s => `[${formatTimestamp(s.start_ms)}] ${s.text}`).join('\\n');
    } else {
      textToCopy = state.segments.map(s => s.text).join(' ');
    }

    try {
      await navigator.clipboard.writeText(textToCopy);
      const originalText = dom.btnCopyTranscript.innerHTML;
      dom.btnCopyTranscript.innerHTML = '✅ Copied!';
      setTimeout(() => {
        dom.btnCopyTranscript.innerHTML = originalText;
      }, 2000);
    } catch (err) {
      console.error('Failed to copy text', err);
    }
  });
}

// ============================================
// Tauri Event Listeners
// ============================================
function setupTauriListeners() {
  // Transcription progress events
  listen('transcription-progress', (event) => {
    const { stage, progress, message } = event.payload;
    updateProgress(stage, progress, message);
  });

  // Model download progress
  listen('model-download-progress', (event) => {
    const { model, progress, downloaded_mb, total_mb, speed_mbps, eta_secs } = event.payload;
    const progressFill = document.getElementById(`progress-fill-${model}`);
    if (progressFill) {
      progressFill.style.width = `${progress}%`;
    }
    const btn = dom.modelList.querySelector(`.btn-download[data-model="${model}"]`);
    if (btn) {
      let etaText = eta_secs > 60 
        ? `${Math.floor(eta_secs / 60)}m ${eta_secs % 60}s` 
        : `${eta_secs}s`;
      let speedText = speed_mbps ? speed_mbps.toFixed(1) : "0.0";
      
      btn.textContent = `${progress}% (${downloaded_mb}/${total_mb} MB) - ${speedText} MB/s, ETA: ${etaText}`;
    }
  });

  // YouTube progress
  listen('youtube-progress', (event) => {
    const { stage, message } = event.payload;
    if (stage === 'fetching' || stage === 'downloading') {
      updateProgress(stage, 50, message);
    }
  });

  // Updater progress
  listen('update-progress', (event) => {
    const p = event.payload;
    if (!p) return;
    dom.progressSection.classList.remove('hidden');
    const eta = typeof p.eta_secs === 'number' ? ` • ETA: ${p.eta_secs}s` : '';
    const speed = typeof p.speed_mbps === 'number' ? ` • ${p.speed_mbps.toFixed(1)} MB/s` : '';
    const msg = p.event === 'Installing'
      ? 'Installing update...'
      : `Updating...${speed}${eta}`;
    updateProgress('updating', p.percent || 0, msg);
  });
}

// ============================================
// Start
// ============================================
document.addEventListener('DOMContentLoaded', init);
