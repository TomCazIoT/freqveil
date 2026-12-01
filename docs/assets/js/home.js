// Landing page behaviour: animated hero background, terminal replay, copy
// button and the interactive QIM lab. Everything degrades to a readable
// static page without JavaScript, and animations stop when the visitor asks
// for reduced motion.
(function () {
  "use strict";

  const reduceMotion = window.matchMedia("(prefers-reduced-motion: reduce)").matches;
  const css = (name) => getComputedStyle(document.documentElement).getPropertyValue(name).trim();

  // Canvas sized to its CSS box at the device pixel ratio. Returns a context
  // whose units are CSS pixels.
  function fitCanvas(canvas) {
    const dpr = Math.min(window.devicePixelRatio || 1, 2);
    const w = canvas.clientWidth;
    const h = canvas.clientHeight;
    if (canvas.width !== Math.round(w * dpr) || canvas.height !== Math.round(h * dpr)) {
      canvas.width = Math.round(w * dpr);
      canvas.height = Math.round(h * dpr);
    }
    const ctx = canvas.getContext("2d");
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    return { ctx, w, h };
  }

  // ───────────────────────── Copy buttons ─────────────────────────
  for (const button of document.querySelectorAll("[data-copy]")) {
    button.addEventListener("click", async () => {
      const source = document.getElementById(button.dataset.copy);
      try {
        await navigator.clipboard.writeText(source.textContent.trim());
        button.textContent = "Copied";
      } catch (_) {
        button.textContent = "Failed";
      }
      setTimeout(() => (button.textContent = "Copy"), 1500);
    });
  }

  // ───────────────────────── Hero background ─────────────────────────
  // Decorative: a scrolling waveform cut into blocks, some of which shed
  // bits. It illustrates the idea; it is not real data.
  (function hero() {
    const canvas = document.getElementById("hero-canvas");
    if (!canvas) return;
    const particles = [];
    let t = 0;
    let running = true;
    let last = 0;

    function wave(x, time) {
      const env = 0.55 + 0.45 * Math.sin(x * 0.004 + time * 0.6);
      return env * (
        0.55 * Math.sin(x * 0.045 + time * 2.1) +
        0.28 * Math.sin(x * 0.11 - time * 3.3) +
        0.17 * Math.sin(x * 0.23 + time * 1.7)
      );
    }

    function draw(now) {
      if (!running) return;
      const dt = last ? Math.min((now - last) / 1000, 0.05) : 0.016;
      last = now;
      t += dt;
      const { ctx, w, h } = fitCanvas(canvas);
      ctx.clearRect(0, 0, w, h);
      const accent = css("--accent");
      const payload = css("--payload");
      const line = css("--line-2");
      // The waveform lives in the band reserved below the hero content.
      const amp = Math.min(h * 0.09, 52);
      const mid = h - amp * 1.4 - 6;
      const block = 64;
      const offset = (t * 40) % block;

      // Block grid, payload blocks tinted.
      for (let i = -1, x = -offset; x < w; i++, x += block) {
        const index = Math.floor((t * 40) / block) + i;
        const isPayload = (index * 7919) % 5 === 0;
        if (isPayload) {
          const g = ctx.createLinearGradient(0, mid - amp * 1.3, 0, mid + amp * 1.3);
          g.addColorStop(0, "transparent");
          g.addColorStop(0.5, payload + "22");
          g.addColorStop(1, "transparent");
          ctx.fillStyle = g;
          ctx.fillRect(x, mid - amp * 1.3, block, amp * 2.6);
          if (!reduceMotion && Math.random() < dt * 6) {
            const px = x + Math.random() * block;
            particles.push({ x: px, y: mid - wave(px + t * 40, t) * amp, ch: Math.random() < 0.5 ? "0" : "1", life: 1 });
          }
        }
        ctx.strokeStyle = line;
        ctx.globalAlpha = 0.35;
        ctx.beginPath();
        ctx.moveTo(x + 0.5, mid - amp * 1.25);
        ctx.lineTo(x + 0.5, mid + amp * 1.25);
        ctx.stroke();
        ctx.globalAlpha = 1;
      }

      // Waveform with a soft glow.
      for (const [width, alpha] of [[6, 0.12], [1.6, 0.9]]) {
        ctx.beginPath();
        for (let x = 0; x <= w; x += 2) {
          const y = mid - wave(x + t * 40, t) * amp;
          if (x === 0) ctx.moveTo(x, y); else ctx.lineTo(x, y);
        }
        ctx.strokeStyle = accent;
        ctx.globalAlpha = alpha;
        ctx.lineWidth = width;
        ctx.stroke();
      }
      ctx.globalAlpha = 1;

      // Bits drifting up from the payload blocks.
      ctx.font = "600 12px ui-monospace, Menlo, Consolas, monospace";
      ctx.textAlign = "center";
      for (let i = particles.length - 1; i >= 0; i--) {
        const p = particles[i];
        p.life -= dt * 0.45;
        p.y -= dt * 28;
        p.x -= dt * 40;
        if (p.life <= 0 || p.x < -10) { particles.splice(i, 1); continue; }
        ctx.globalAlpha = p.life * 0.85;
        ctx.fillStyle = payload;
        ctx.fillText(p.ch, p.x, p.y);
      }
      ctx.globalAlpha = 1;

      if (!reduceMotion) requestAnimationFrame(draw);
    }

    if ("IntersectionObserver" in window && !reduceMotion) {
      new IntersectionObserver(([entry]) => {
        const visible = entry.isIntersecting;
        if (visible && !running) { running = true; last = 0; requestAnimationFrame(draw); }
        running = visible;
      }).observe(canvas);
    }
    window.addEventListener("resize", () => { if (reduceMotion) { running = true; draw(0); } });
    requestAnimationFrame(draw);
  })();

  // ───────────────────────── Terminal replay ─────────────────────────
  (function terminal() {
    const body = document.getElementById("term-body");
    const replay = document.getElementById("term-replay");
    if (!body) return;
    // The static markup is the source of truth: one span per line.
    const lines = Array.from(body.children).map((span) => ({
      cls: span.className,
      text: span.textContent.replace(/^\$\s*/, ""),
      isCmd: span.classList.contains("t-cmd"),
    }));
    if (reduceMotion) { replay.hidden = true; return; }

    let token = 0;
    const sleep = (ms) => new Promise((r) => setTimeout(r, ms));

    async function play() {
      const mine = ++token;
      body.textContent = "";
      const cursor = document.createElement("span");
      cursor.className = "cursor";
      for (const line of lines) {
        const span = document.createElement("span");
        span.className = line.cls;
        if (line.isCmd) {
          const ps = document.createElement("span");
          ps.className = "t-ps";
          ps.textContent = "$";
          span.appendChild(ps);
          span.appendChild(document.createTextNode(" "));
          const text = document.createTextNode("");
          span.appendChild(text);
          body.appendChild(span);
          body.appendChild(cursor);
          await sleep(350);
          for (const ch of line.text) {
            if (mine !== token) return;
            text.data += ch;
            await sleep(12 + Math.random() * 26);
          }
          await sleep(280);
        } else {
          span.textContent = line.text;
          body.insertBefore(span, cursor);
          await sleep(140);
        }
        if (mine !== token) return;
        body.insertBefore(document.createTextNode("\n"), cursor);
      }
      body.appendChild(document.createElement("span")).className = "t-ps";
      body.lastChild.textContent = "$ ";
      body.appendChild(cursor);
    }

    replay.addEventListener("click", play);
    if ("IntersectionObserver" in window) {
      const io = new IntersectionObserver(([entry]) => {
        if (entry.isIntersecting) { io.disconnect(); play(); }
      }, { threshold: 0.4 });
      io.observe(body);
    }
  })();

  // ───────────────────────── QIM lab ─────────────────────────
  // Same conventions as freqveil format v2: orthonormal DCT-II on blocks of
  // N = 64 samples, one bit per AC coefficient (1..63), data bytes MSB
  // first, and the QIM rule of `docs/ALGORITHMS.md`. Rounding is half away
  // from zero, like Rust's f64::round.
  (function lab() {
    const root = document.getElementById("lab");
    if (!root) return;

    const N = 64;
    const AC = N - 1;
    const $ = (id) => document.getElementById(id);
    const el = {
      msg: $("lab-msg"), q: $("lab-q"), noise: $("lab-noise"), noiseOut: $("lab-noise-out"),
      reroll: $("lab-reroll"), prev: $("lab-prev"), next: $("lab-next"),
      blockN: $("lab-block-n"), blockTotal: $("lab-block-total"), gain: $("lab-gain"),
      ruler: $("lab-ruler"), wave: $("lab-wave"), bits: $("lab-bits"),
      rBits: $("lab-r-bits"), rSnr: $("lab-r-snr"), rMax: $("lab-r-max"),
      rBer: $("lab-r-ber"), rMsg: $("lab-r-msg"), verdict: $("lab-verdict"),
    };

    const state = { Q: 16, noise: 0, seed: 1, block: 0, result: null };

    const round = (x) => Math.sign(x) * Math.round(Math.abs(x));
    const clamp16 = (v) => Math.max(-32768, Math.min(32767, v));

    // Orthonormal DCT-II and its inverse (DCT-III), precomputed basis.
    const basis = [];
    for (let k = 0; k < N; k++) {
      const s = k === 0 ? Math.sqrt(1 / N) : Math.sqrt(2 / N);
      const row = new Float64Array(N);
      for (let n = 0; n < N; n++) row[n] = s * Math.cos((Math.PI * (n + 0.5) * k) / N);
      basis.push(row);
    }
    function dct(x) {
      const X = new Float64Array(N);
      for (let k = 0; k < N; k++) { let a = 0; for (let n = 0; n < N; n++) a += x[n] * basis[k][n]; X[k] = a; }
      return X;
    }
    function idct(X) {
      const x = new Float64Array(N);
      for (let n = 0; n < N; n++) { let a = 0; for (let k = 0; k < N; k++) a += X[k] * basis[k][n]; x[n] = a; }
      return x;
    }

    // Deterministic PRNG so a noise draw can be reproduced.
    function mulberry32(seed) {
      return function () {
        seed |= 0; seed = (seed + 0x6d2b79f5) | 0;
        let t = Math.imul(seed ^ (seed >>> 15), 1 | seed);
        t = (t + Math.imul(t ^ (t >>> 7), 61 | t)) ^ t;
        return ((t ^ (t >>> 14)) >>> 0) / 4294967296;
      };
    }

    // A chord-like 16-bit mono signal at 44.1 kHz, about -9 dBFS.
    function signal(length) {
      const fs = 44100;
      const rng = mulberry32(7);
      const out = new Int32Array(length);
      for (let n = 0; n < length; n++) {
        const t = n / fs;
        const v = 6000 * Math.sin(2 * Math.PI * 196 * t + 0.3) +
          3600 * Math.sin(2 * Math.PI * 246.9 * t + 1.1) +
          2400 * Math.sin(2 * Math.PI * 293.7 * t + 2.0) +
          900 * Math.sin(2 * Math.PI * 1568 * t) +
          300 * (rng() * 2 - 1);
        out[n] = clamp16(round(v));
      }
      return out;
    }

    function toBits(bytes) {
      const bits = [];
      for (const b of bytes) for (let i = 7; i >= 0; i--) bits.push((b >> i) & 1);
      return bits;
    }

    function embedCoefficient(c, bit, Q) {
      let q = round(c / Q);
      if (((q % 2) + 2) % 2 !== bit) q = c / Q >= q ? q + 1 : q - 1;
      return q * Q;
    }

    function run() {
      const bytes = new TextEncoder().encode(el.msg.value);
      const bits = toBits(bytes);
      const blocks = Math.max(1, Math.ceil(bits.length / AC));
      const x = signal(blocks * N);
      const Q = state.Q;
      const stego = new Int32Array(x.length);
      const perBlock = [];

      for (let b = 0; b < blocks; b++) {
        const block = Float64Array.from(x.subarray(b * N, (b + 1) * N));
        const X = dct(block);
        const Y = Float64Array.from(X);
        for (let k = 1; k < N; k++) {
          const i = b * AC + (k - 1);
          if (i < bits.length) Y[k] = embedCoefficient(X[k], bits[i], Q);
        }
        const y = idct(Y);
        for (let n = 0; n < N; n++) stego[b * N + n] = clamp16(round(y[n]));
        perBlock.push({ X, Y });
      }

      // Noise, then extraction from the integer samples.
      const rng = mulberry32(state.seed);
      const received = new Int32Array(stego.length);
      for (let n = 0; n < stego.length; n++) {
        const e = state.noise ? Math.floor(rng() * (2 * state.noise + 1)) - state.noise : 0;
        received[n] = clamp16(stego[n] + e);
      }
      const readBits = [];
      for (let b = 0; b < blocks; b++) {
        const R = dct(Float64Array.from(received.subarray(b * N, (b + 1) * N)));
        perBlock[b].R = R;
        for (let k = 1; k < N; k++) {
          const i = b * AC + (k - 1);
          if (i < bits.length) readBits.push(((round(R[k] / Q) % 2) + 2) % 2);
        }
      }

      let errors = 0;
      for (let i = 0; i < bits.length; i++) if (bits[i] !== readBits[i]) errors++;
      let sig = 0, err = 0, maxDiff = 0;
      for (let n = 0; n < x.length; n++) {
        const d = stego[n] - x[n];
        sig += x[n] * x[n]; err += d * d;
        maxDiff = Math.max(maxDiff, Math.abs(d));
      }
      const outBytes = new Uint8Array(bytes.length);
      for (let i = 0; i < readBits.length; i++) outBytes[i >> 3] |= readBits[i] << (7 - (i & 7));

      state.block = Math.min(state.block, blocks - 1);
      state.result = { bits, readBits, blocks, x, stego, received, perBlock, errors, sig, err, maxDiff, outBytes };
      render();
    }

    function render() {
      const r = state.result;
      el.blockN.textContent = String(state.block + 1);
      el.blockTotal.textContent = String(r.blocks);
      el.prev.disabled = state.block === 0;
      el.next.disabled = state.block >= r.blocks - 1;

      el.rBits.textContent = r.bits.length + " bits · " + r.blocks + (r.blocks > 1 ? " blocks" : " block");
      el.rSnr.textContent = r.err === 0 ? "∞" : (10 * Math.log10(r.sig / r.err)).toFixed(1) + " dB";
      el.rMax.textContent = "±" + r.maxDiff + " / 32768";
      el.rBer.textContent = r.bits.length ? r.errors + " / " + r.bits.length : "–";
      const text = new TextDecoder("utf-8", { fatal: false }).decode(r.outBytes);
      el.rMsg.textContent = r.bits.length ? JSON.stringify(text) : "(empty message)";

      el.verdict.className = "lab__verdict " + (r.errors ? "is-ko" : "is-ok");
      if (!r.bits.length) {
        el.verdict.textContent = "Nothing to hide yet: type a message.";
      } else if (!r.errors) {
        el.verdict.textContent = state.noise
          ? "All bits read back correctly despite the noise: every coefficient stayed within Q/2 of its lattice point."
          : "All bits read back correctly after rounding to 16-bit integers.";
      } else {
        el.verdict.textContent = r.errors + " bit" + (r.errors > 1 ? "s" : "") +
          " flipped. freqveil would refuse this payload (CRC-32 / GCM tag) instead of returning damaged data." +
          (state.Q < 16 && !state.noise ? " With Q below 16, integer rounding alone can push a coefficient past Q/2." : "");
      }

      renderBits();
      drawRuler();
      drawWave();
    }

    function renderBits() {
      const r = state.result;
      el.bits.textContent = "";
      const bytes = new TextEncoder().encode(el.msg.value);
      const first = state.block * AC;
      const frag = document.createDocumentFragment();
      for (let byte = 0; byte < bytes.length; byte++) {
        const group = document.createElement("span");
        group.className = "bit-char";
        const c = document.createElement("span");
        c.className = "bit-char__c";
        const b = bytes[byte];
        c.textContent = b >= 0x20 && b < 0x7f ? String.fromCharCode(b) : "·";
        group.appendChild(c);
        for (let j = 0; j < 8; j++) {
          const i = byte * 8 + j;
          const s = document.createElement("span");
          s.className = "bit bit--" + r.bits[i];
          if (r.readBits[i] !== r.bits[i]) s.className += " bit--err";
          if (i >= first && i < first + AC) s.className += " bit--cur";
          s.textContent = String(r.bits[i]);
          group.appendChild(s);
        }
        frag.appendChild(group);
      }
      el.bits.appendChild(frag);
    }

    function drawRuler() {
      const r = state.result;
      const { ctx, w, h } = fitCanvas(el.ruler);
      ctx.clearRect(0, 0, w, h);
      const c0 = css("--accent"), c1 = css("--payload"), muted = css("--muted"), danger = css("--danger"), line = css("--line");
      const pad = { l: 26, r: 6, t: 10, b: 18 };
      const plotW = w - pad.l - pad.r, plotH = h - pad.t - pad.b;
      const yOf = (v) => pad.t + plotH * (1 - (v + 1.6) / 3.2);
      const colW = plotW / AC;
      const { X, Y, R } = r.perBlock[state.block];
      const Q = state.Q;

      ctx.font = "10px ui-monospace, Menlo, Consolas, monospace";
      ctx.fillStyle = muted;
      ctx.textAlign = "right";
      ctx.textBaseline = "middle";
      for (const v of [-1, 0, 1]) {
        ctx.fillText(v > 0 ? "+1" : String(v), pad.l - 6, yOf(v));
        ctx.strokeStyle = line;
        ctx.setLineDash([2, 4]);
        ctx.beginPath(); ctx.moveTo(pad.l, yOf(v)); ctx.lineTo(w - pad.r, yOf(v)); ctx.stroke();
      }
      ctx.setLineDash([]);

      for (let k = 1; k < N; k++) {
        const i = state.block * AC + (k - 1);
        const used = i < r.bits.length;
        const cx = pad.l + colW * (k - 0.5);
        const q0 = round(X[k] / Q);
        const rad = Math.max(1.6, Math.min(3.2, colW * 0.3));
        ctx.globalAlpha = used ? 1 : 0.18;
        for (const j of [-1, 0, 1]) {
          const parity = (((q0 + j) % 2) + 2) % 2;
          ctx.fillStyle = parity ? c1 : c0;
          ctx.beginPath(); ctx.arc(cx, yOf(j), rad * 0.75, 0, Math.PI * 2); ctx.fill();
        }
        if (used) {
          const from = X[k] / Q - q0;
          const to = Y[k] / Q - q0;
          ctx.strokeStyle = muted;
          ctx.lineWidth = 1;
          ctx.beginPath(); ctx.moveTo(cx, yOf(from)); ctx.lineTo(cx, yOf(to)); ctx.stroke();
          ctx.beginPath(); ctx.arc(cx, yOf(from), rad, 0, Math.PI * 2); ctx.stroke();
          const target = r.bits[i] ? c1 : c0;
          ctx.fillStyle = target;
          ctx.beginPath(); ctx.arc(cx, yOf(to), rad * 1.35, 0, Math.PI * 2); ctx.fill();
          if (r.readBits[i] !== r.bits[i]) {
            const got = Math.max(-1.55, Math.min(1.55, R[k] / Q - q0));
            ctx.strokeStyle = danger;
            ctx.lineWidth = 2;
            ctx.beginPath(); ctx.arc(cx, yOf(got), rad * 2, 0, Math.PI * 2); ctx.stroke();
            ctx.lineWidth = 1;
          }
        }
      }
      ctx.globalAlpha = 1;
      ctx.fillStyle = muted;
      ctx.textAlign = "left";
      ctx.textBaseline = "alphabetic";
      ctx.fillText("k = 1", pad.l, h - 4);
      ctx.textAlign = "right";
      ctx.fillText("k = 63", w - pad.r, h - 4);
    }

    function drawWave() {
      const r = state.result;
      const { ctx, w, h } = fitCanvas(el.wave);
      ctx.clearRect(0, 0, w, h);
      const accent = css("--accent"), payload = css("--payload"), muted = css("--muted"), line = css("--line");
      const s = state.block * N;
      const a = r.x.subarray(s, s + N), b = r.stego.subarray(s, s + N);
      // Top band: the samples, scaled to their own range. Bottom band: the
      // difference on the same vertical scale, multiplied by a round gain.
      let lo = Infinity, hi = -Infinity, maxD = 0;
      for (let n = 0; n < N; n++) {
        lo = Math.min(lo, a[n], b[n]); hi = Math.max(hi, a[n], b[n]);
        maxD = Math.max(maxD, Math.abs(b[n] - a[n]));
      }
      const top = { y0: 8, y1: h * 0.56 };
      const bottom = { mid: h * 0.8, half: h * 0.17 };
      const span = Math.max(hi - lo, 1);
      const scale = (top.y1 - top.y0) / span;
      const yTop = (v) => top.y1 - (v - lo) * scale;
      const gains = [1, 2, 5, 10, 20, 50, 100, 200, 500, 1000];
      let gain = 1;
      for (const g of gains) if (maxD * g * scale <= bottom.half) gain = g;
      el.gain.textContent = String(gain);
      const xOf = (n) => 6 + (w - 12) * (n / (N - 1));

      ctx.strokeStyle = line;
      ctx.beginPath(); ctx.moveTo(0, bottom.mid); ctx.lineTo(w, bottom.mid); ctx.stroke();
      ctx.beginPath(); ctx.moveTo(0, (top.y1 + bottom.mid - bottom.half) / 2); ctx.lineTo(w, (top.y1 + bottom.mid - bottom.half) / 2);
      ctx.setLineDash([2, 4]); ctx.stroke(); ctx.setLineDash([]);

      const barW = Math.max(1.5, (w - 12) / N * 0.55);
      ctx.fillStyle = payload;
      ctx.globalAlpha = 0.8;
      for (let n = 0; n < N; n++) {
        const d = (b[n] - a[n]) * gain * scale;
        ctx.fillRect(xOf(n) - barW / 2, Math.min(bottom.mid, bottom.mid - d), barW, Math.max(1, Math.abs(d)));
      }
      ctx.globalAlpha = 1;

      for (const [series, color, width] of [[a, muted, 4], [b, accent, 1.6]]) {
        ctx.strokeStyle = color;
        ctx.lineWidth = width;
        ctx.globalAlpha = series === a ? 0.6 : 1;
        ctx.beginPath();
        for (let n = 0; n < N; n++) {
          const y = yTop(series[n]);
          if (n === 0) ctx.moveTo(xOf(n), y); else ctx.lineTo(xOf(n), y);
        }
        ctx.stroke();
      }
      ctx.globalAlpha = 1;
      ctx.lineWidth = 1;
    }

    // Controls.
    el.msg.addEventListener("input", () => { state.block = 0; run(); });
    for (const button of el.q.querySelectorAll("button")) {
      button.addEventListener("click", () => {
        for (const other of el.q.querySelectorAll("button")) other.setAttribute("aria-checked", "false");
        button.setAttribute("aria-checked", "true");
        state.Q = Number(button.dataset.q);
        run();
      });
    }
    el.noise.addEventListener("input", () => {
      state.noise = Number(el.noise.value);
      el.noiseOut.textContent = "±" + state.noise;
      run();
    });
    el.reroll.addEventListener("click", () => { state.seed = (state.seed * 48271) % 2147483647; run(); });
    el.prev.addEventListener("click", () => { state.block = Math.max(0, state.block - 1); render(); });
    el.next.addEventListener("click", () => { state.block = Math.min(state.result.blocks - 1, state.block + 1); render(); });
    let resizeTimer = 0;
    window.addEventListener("resize", () => {
      clearTimeout(resizeTimer);
      resizeTimer = setTimeout(() => { drawRuler(); drawWave(); }, 100);
    });
    window.matchMedia("(prefers-color-scheme: light)").addEventListener?.("change", render);

    run();
  })();
})();
