// LRCLIB supplies line timestamps in seconds. Windows supplies the playback clock.
function parseLrc(raw) {
  const offset = Number(raw.match(/\[offset:\s*([+-]?\d+)\s*\]/i)?.[1] || 0) / 1000;
  const lines = [];
  for (const row of raw.split(/\r?\n/)) {
    let remaining = row.trimStart();
    const times = [];
    let match;
    while ((match = /^\[(\d+):([0-5]\d)(?:[.:](\d{1,3}))?\]/.exec(remaining))) {
      const [, minutes, seconds, fraction] = match;
      times.push(Number(minutes) * 60 + Number(seconds) + Number('0.' + (fraction || 0)) - offset);
      remaining = remaining.slice(match[0].length).trimStart();
    }
    const pieces = [...remaining.matchAll(/<(\d+):([0-5]\d)(?:[.:](\d{1,3}))?>/g)];
    for (const at of times) {
      if (!pieces.length) { lines.push({at, text: remaining.trimEnd()}); continue; }
      const words = [];
      const prefix = remaining.slice(0, pieces[0].index);
      if (prefix) words.push({at, text: prefix});
      let end;
      pieces.forEach(([tag, min, sec, frac], i) => {
        const start = Number(min) * 60 + Number(sec) + Number('0.' + (frac || 0)) - offset + at - times[0];
        const text = remaining.slice(pieces[i].index + tag.length, pieces[i + 1]?.index);
        if (text) words.push({at:start, text});
        else if (i === pieces.length - 1) end = start;
      });
      lines.push({at, end, words, text: words.map(w => w.text).join('')});
    }
  }
  return lines.sort((a, b) => a.at - b.at);
}

async function lookupLyrics(track, signal) {
  const query = {track_name: track.title, artist_name: track.artist};
  async function request(path, params) {
    const response = await fetch('https://lrclib.net/api/' + path + '?' + new URLSearchParams(params), {
      signal, credentials: 'omit', referrerPolicy: 'no-referrer'
    });
    if (response.status === 404) return null;
    if (!response.ok) throw Error('LRCLIB ' + response.status);
    return response.json();
  }
  function lyrics(record) {
    let lines = [];
    if (record?.lyricsfile && record.hasWordSync !== false) {
      try {
        const doc = jsyaml.load(record.lyricsfile, {schema: jsyaml.JSON_SCHEMA});
        for (const line of doc.lines) {
          if (!Number.isFinite(line?.start_ms)) continue;
          const words = Array.isArray(line.words) && line.words.every(w => Number.isFinite(w?.start_ms) && typeof w.text === 'string')
            ? line.words.map(w => ({text:w.text, at:w.start_ms / 1000, end:Number.isFinite(w.end_ms) ? w.end_ms / 1000 : undefined})) : [];
          lines.push({at:line.start_ms / 1000, end:Number.isFinite(line.end_ms) ? line.end_ms / 1000 : undefined,
            text:words.length ? words.map(w => w.text).join('') : String(line.text || ''), words});
        }
        lines.sort((a, b) => a.at - b.at);
      } catch { lines = []; }
    }
    if (!lines.some(line => line.text)) lines = parseLrc(record?.syncedLyrics || '');
    return lines.some(line => line.text) ? {lines} : null;
  }
  const normal = str => (str || '').normalize('NFKC').toLowerCase().replace(/[\p{P}\p{Z}]+/gu, ' ').trim();
  let record;
  if (track.album && track.duration > 0) {
    record = await request('get', {...query, album_name: track.album, duration: Math.round(track.duration)});
    const exact = lyrics(record);
    if (exact) return exact;
  }
  if (!record?.instrumental) {
    const candidates = (await request('search', query) || []).filter(item =>
      normal(item.trackName) === normal(track.title) && normal(item.artistName) === normal(track.artist)
      && (!(track.duration > 0) || Math.abs(track.duration - item.duration) <= 3));
    candidates.sort((a, b) => Number(normal(b.albumName) === normal(track.album)) - Number(normal(a.albumName) === normal(track.album))
      || Math.abs(a.duration - track.duration) - Math.abs(b.duration - track.duration));
    for (const item of candidates) {
      const result = lyrics(item);
      if (result) return result;
    }
    record ||= candidates[0];
  }
  return {message: record?.instrumental ? 'Bản nhạc không lời.' : record?.plainLyrics ?
    'Bài này có lời nhưng chưa có mốc thời gian.' : 'Chưa tìm thấy lời đồng bộ cho bản thu này.'};
}

function createDesktopLyrics({$, state, updateIdle, seek, marquee}) {
  const cache = new Map();
  let key, request, result = {}, track, anchor = 0, received = 0, current = -2, timer;
  const box = $('lyricsBox'), stage = $('fullLyricsStage');
  let parts = [];
  function prepareFill(line, next, nodes) {
    const end = Math.min(line.end ?? next, next);
    const text = line.text || '♪';
    // Without word timestamps, distribute a continuous sweep across the text of the line.
    let chars = 0;
    const words = line.words?.length ? line.words : (text.match(/\s*\S+\s*|\s+/gu) || []).map(chunk => {
      const at = line.at + (end - line.at) * chars / text.length;
      chars += chunk.length;
      return {at, text:chunk};
    });
    for (const node of nodes) node.replaceChildren();
    return words.map((word, i) => ({
      at:word.at, end:Math.min(word.end ?? Infinity, words[i + 1]?.at ?? end, end),
      spans:nodes.map(node => {
        const span = document.createElement('span');
        span.className = 'sung-part';
        span.textContent = word.text;
        node.append(span);
        return span;
      })
    }));
  }
  function paintFill(at) {
    for (const part of parts) {
      const fraction = at < part.at ? 0 : at >= part.end ? 1 : (at - part.at) / (part.end - part.at);
      const percent = state.reducedMotion ? (at >= part.at ? 100 : 0) : Math.round(1000 * fraction) / 10;
      if (percent === part.percent) continue;
      part.percent = percent;
      for (const span of part.spans) span.style.setProperty('--sung', percent + '%');
    }
  }
  function element(className, text) {
    const node = document.createElement('div');
    node.className = className;
    node.textContent = text;
    return node;
  }
  function show(value) {
    parts = [];
    result = value;
    current = -2;
    const rows = document.createDocumentFragment();
    const full = element('full-lyrics-track', '');
    for (const line of value.lines || []) {
      const row = element('lyric-line', line.text || '♪');
      const big = element('full-lyric-row is-future', line.text || '♪');
      const jump = () => seek(line.at - state.lyricOffset);
      row.onclick = big.onclick = jump;
      rows.append(row);
      full.append(big);
    }
    if (!value.lines) {
      rows.append(element('lyric-line', value.message));
      full.append(element('full-lyric-row is-future', value.message));
    }
    box.replaceChildren(rows);
    stage.replaceChildren(full);
    state.mediaMissing = !value.lines;
    updateIdle();
    draw();
  }
  function draw() {
    clearTimeout(timer);
    if (!track || !(track.duration > 0) || !Number.isFinite(track.position)) return;
    const rate = track.playing ? track.rate ?? 1 : 0;
    const seconds = Math.min(track.duration, Math.max(0, anchor + (performance.now() - received) / 1000 * rate));
    const percentage = Math.round(seconds / track.duration * 100);
    for (const id of ['mediaSeek', 'fullLyricsSeek']) {
      if (!$(id).matches(':active')) $(id).value = percentage;
    }
    const at = seconds + state.lyricOffset, lines = result.lines || [];
    let low = 0, high = lines.length;
    while (low < high) {
      const mid = (low + high) >>> 1;
      if (lines[mid].at <= at) low = mid + 1; else high = mid;
    }
    const index = low - 1, full = stage.firstElementChild;
    if (lines.length && index !== current) {
      if (current >= 0) {
        box.children[current].classList.remove('active');
        box.children[current].textContent = full.children[current].textContent = lines[current].text || '♪';
      }
      parts = [];
      current = index;
      const row = box.children[index];
      if (row) {
        row.classList.add('active');
        parts = prepareFill(lines[index], lines[index+1]?.at ?? track.duration, [row, full.children[index]]);
        box.scrollTop = Math.max(0, row.offsetTop - box.offsetTop - 24);
      }
      for (let i = 0; i < full.children.length; i++)
        full.children[i].className = 'full-lyric-row ' + (i === index ? 'is-active' : i < index ? 'is-past' : 'is-future');
      const active = full.children[Math.max(0, index)];
      full.style.transform = 'translateY(-' + (active.offsetTop + active.offsetHeight / 2) + 'px)';
      $('idleLyricText').textContent = lines[index]?.text || '♪';
      requestAnimationFrame(marquee);
    }
    const lyricsVisible = state.mode === 'fullLyrics' || (state.mode === 'expanded' && state.activeTab === 'media');
    if (lyricsVisible) paintFill(at);
    if (index >= 0 && state.mode === 'fullLyrics') {
      // The stage may have been hidden when this line first became active.
      const row = full.children[index];
      full.style.transform = 'translateY(-' + (row.offsetTop + row.offsetHeight / 2) + 'px)';
    }
    if (rate > 0 && seconds < track.duration && (state.mode === 'fullLyrics' || state.idleLyricsOn ||
        (state.mode === 'expanded' && state.activeTab === 'media'))) {
      const untilNext = low < lines.length ? (lines[low].at - at) * 1000 / rate : Infinity;
      timer = setTimeout(draw, Math.max(16, Math.min(lyricsVisible && parts.length ? 32 : 1000, untilNext)));
    }
  }
  function setTrack(next, retry = false) {
    track = next;
    received = performance.now();
    const age = next?.updated > 0 ? Math.max(0, (Date.now() - next.updated) / 1000) : 0;
    anchor = next ? next.position + (next.playing ? age * (next.rate ?? 1) : 0) : 0;
    const timed = next?.duration > 0 && Number.isFinite(next.position);
    const identity = JSON.stringify([next?.source, next?.title, next?.artist, next?.album, Math.round(next?.duration || 0), timed]);
    if (identity === key && !retry) { draw(); return; }
    key = identity;
    request?.abort();
    if (!next || !next.title || !next.artist || !timed) {
      show({message: !next ? 'Mở một bài hát để xem lời.' : !timed ? 'Ứng dụng phát chưa cung cấp vị trí bài hát.' : 'Nguồn phát thiếu tên bài hoặc nghệ sĩ để tìm lời.'});
      return;
    }
    if (cache.has(key) && !retry) { show(cache.get(key)); return; }
    show({message: 'Đang tìm lời đồng bộ…'});
    const controller = request = new AbortController();
    const timeout = setTimeout(() => controller.abort(), 15000);
    lookupLyrics(next, controller.signal).then(value => {
      if (request !== controller || key !== identity) return;
      cache.set(key, value);
      if (cache.size > 8) cache.delete(cache.keys().next().value);
      show(value);
    }).catch(() => {
      if (request === controller && key === identity) show({message: 'Không tải được lời. Bấm Làm mới để thử lại.'});
    }).finally(() => clearTimeout(timeout));
  }
  return {setTrack, draw};
}
