
    (() => {
      const WASM_FILE = "_tmp_vgz_full_test.wasm";
      const canvas = document.getElementById('vgzCanvas');
      const ctx = canvas.getContext('2d', { alpha: false });
      const stageEl = document.getElementById('stage');
      const statusEl = document.getElementById('statusLine');
      const consoleEl = document.getElementById('consoleOut');
      const btnRun = document.getElementById('btnRun');
      const btnPause = document.getElementById('btnPause');
      const btnPng = document.getElementById('btnPng');
      const btnFull = document.getElementById('btnFull');
      const wasmPicker = document.getElementById('wasmPicker');
      const decoder = new TextDecoder('utf-8');
      let activeExports = null;
      let activeMemory = null;
      let cachedBytes = null;
      let imageData = null;
      let paused = false;
      let rafId = 0;
      let frames = 0;
      let lastPtr = { x: 0, y: 0, down: 0 };

      class WasiExit extends Error {
        constructor(code) { super('WASI exit ' + code); this.code = code; }
      }

      function logLine(prefix, text) {
        consoleEl.textContent += (prefix ? prefix + text : text);
        consoleEl.scrollTop = consoleEl.scrollHeight;
      }

      function createWasiImports(getMem) {
        return {
          wasi_snapshot_preview1: {
            fd_write(fd, iovsPtr, iovsLen, nwrittenPtr) {
              const mem = getMem();
              if (!mem) return 8;
              const dv = new DataView(mem.buffer);
              const u8 = new Uint8Array(mem.buffer);
              let total = 0;
              let txt = '';
              for (let i = 0; i < iovsLen; i++) {
                const base = iovsPtr + i * 8;
                const ptr = dv.getUint32(base, true);
                const len = dv.getUint32(base + 4, true);
                if (len > 0) {
                  txt += decoder.decode(u8.subarray(ptr, ptr + len));
                  total += len;
                }
              }
              if (txt.length > 0) logLine(fd === 2 ? '[stderr] ' : '', txt);
              dv.setUint32(nwrittenPtr, total, true);
              return 0;
            },
            fd_read(fd, iovsPtr, iovsLen, nreadPtr) {
              const mem = getMem();
              if (mem) new DataView(mem.buffer).setUint32(nreadPtr, 0, true);
              return 0;
            },
            clock_time_get(clockId, precision, timePtr) {
              const mem = getMem();
              if (!mem) return 28;
              const nowMs = clockId === 0 ? Date.now() : performance.now();
              const ns = BigInt(Math.floor(nowMs * 1000000));
              new DataView(mem.buffer).setBigUint64(timePtr, ns, true);
              return 0;
            },
            proc_exit(code) { throw new WasiExit(code); },
            args_sizes_get(argcPtr, argvBufSizePtr) {
              const mem = getMem();
              if (!mem) return 0;
              const dv = new DataView(mem.buffer);
              dv.setUint32(argcPtr, 0, true);
              dv.setUint32(argvBufSizePtr, 0, true);
              return 0;
            },
            args_get() { return 0; },
            environ_sizes_get(cntPtr, bufSizePtr) {
              const mem = getMem();
              if (!mem) return 0;
              const dv = new DataView(mem.buffer);
              dv.setUint32(cntPtr, 0, true);
              dv.setUint32(bufSizePtr, 0, true);
              return 0;
            },
            environ_get() { return 0; },
            sched_yield() { return 0; },
            path_open() { return 44; },
            fd_close() { return 0; },
            fd_filestat_get() { return 44; },
            path_create_directory() { return 0; },
            path_unlink_file() { return 44; }
          }
        };
      }

      function blitFramebuffer() {
        if (!activeExports || !activeMemory) return;
        const getBuf = activeExports.vgz_obtener_buffer;
        const getW = activeExports.vgz_obtener_ancho || activeExports.vgz_ancho_ventana;
        const getH = activeExports.vgz_obtener_alto || activeExports.vgz_alto_ventana;
        if (!getBuf || !getW || !getH) return;
        const ptr = Number(getBuf());
        const w = Number(getW());
        const h = Number(getH());
        if (ptr <= 0 || w <= 0 || h <= 0) return;
        if (canvas.width !== w || canvas.height !== h || !imageData) {
          canvas.width = w;
          canvas.height = h;
          imageData = ctx.createImageData(w, h);
        }
        const pxCount = w * h;
        const src = new Uint8Array(activeMemory.buffer, ptr, pxCount * 3);
        const dst = imageData.data;
        for (let i = 0, s = 0, d = 0; i < pxCount; i++, s += 3, d += 4) {
          dst[d] = src[s];
          dst[d + 1] = src[s + 1];
          dst[d + 2] = src[s + 2];
          dst[d + 3] = 255;
        }
        ctx.putImageData(imageData, 0, 0);
        frames++;
        statusEl.textContent = 'VGZ ' + w + 'x' + h + ' | cuadro ' + frames + ' | puntero (' + lastPtr.x + ',' + lastPtr.y + ')';
      }

      function forwardPointer(ev, down) {
        const rect = canvas.getBoundingClientRect();
        if (rect.width <= 0 || rect.height <= 0) return;
        const nx = Math.max(0, Math.min(canvas.width - 1, Math.floor(((ev.clientX - rect.left) * canvas.width) / rect.width)));
        const ny = Math.max(0, Math.min(canvas.height - 1, Math.floor(((ev.clientY - rect.top) * canvas.height) / rect.height)));
        lastPtr = { x: nx, y: ny, down };
        if (activeExports && activeExports.vgz_establecer_puntero) {
          try { activeExports.vgz_establecer_puntero(BigInt(nx), BigInt(ny), BigInt(down)); } catch (_) {}
        }
      }

      canvas.addEventListener('pointerdown', (ev) => { canvas.focus(); forwardPointer(ev, 1); });
      canvas.addEventListener('pointermove', (ev) => { forwardPointer(ev, (ev.buttons & 1) ? 1 : lastPtr.down); });
      window.addEventListener('pointerup', (ev) => { forwardPointer(ev, 0); });
      canvas.addEventListener('keydown', (ev) => {
        if (activeExports && activeExports.vgz_establecer_tecla) {
          try { activeExports.vgz_establecer_tecla(BigInt(ev.keyCode || 0), 1n); } catch (_) {}
        }
      });
      canvas.addEventListener('keyup', (ev) => {
        if (activeExports && activeExports.vgz_establecer_tecla) {
          try { activeExports.vgz_establecer_tecla(BigInt(ev.keyCode || 0), 0n); } catch (_) {}
        }
      });

      async function runBytes(bytes) {
        if (rafId) { cancelAnimationFrame(rafId); rafId = 0; }
        cachedBytes = bytes;
        consoleEl.textContent = '';
        frames = 0;
        imageData = null;
        const imports = createWasiImports(() => activeMemory);
        const mod = await WebAssembly.instantiate(bytes, imports);
        activeExports = mod.instance.exports;
        activeMemory = activeExports.memory || null;
        try {
          if (activeExports._start) activeExports._start();
          else if (activeExports.zen_main) activeExports.zen_main();
          else if (activeExports.main) activeExports.main();
        } catch (err) {
          if (!(err instanceof WasiExit)) logLine('[error] ', String(err) + '\n');
        }
        blitFramebuffer();
        const stepFn = activeExports.zen_cuadro || activeExports.zen_frame;
        if (stepFn) {
          const tick = () => {
            if (!paused && activeExports) {
              const activeFn = activeExports.vgz_ventana_activa;
              if (!activeFn || Number(activeFn()) !== 0) {
                try { stepFn(); } catch (_) {}
                blitFramebuffer();
              }
            }
            rafId = requestAnimationFrame(tick);
          };
          rafId = requestAnimationFrame(tick);
        }
      }

      async function bootFromUrl() {
        try {
          const res = await fetch('./' + WASM_FILE);
          if (!res.ok) throw new Error('HTTP ' + res.status);
          const buf = await res.arrayBuffer();
          await runBytes(buf);
        } catch (err) {
          statusEl.textContent = 'No se pudo cargar ./' + WASM_FILE + ' automáticamente (' + err.message + '). Usa Cargar .wasm o sirve esta carpeta por HTTP.';
        }
      }

      btnRun.addEventListener('click', () => { if (cachedBytes) runBytes(cachedBytes); else bootFromUrl(); });
      btnPause.addEventListener('click', () => { paused = !paused; btnPause.textContent = paused ? 'Reanudar' : 'Pausar'; });
      btnPng.addEventListener('click', () => {
        const a = document.createElement('a');
        a.download = 'vgz_frame.png';
        a.href = canvas.toDataURL('image/png');
        a.click();
      });
      btnFull.addEventListener('click', () => {
        if (document.fullscreenElement) document.exitFullscreen();
        else if (stageEl.requestFullscreen) stageEl.requestFullscreen();
      });
      wasmPicker.addEventListener('change', async (ev) => {
        const f = ev.target.files && ev.target.files[0];
        if (!f) return;
        await runBytes(await f.arrayBuffer());
      });
      bootFromUrl();
    })();
  