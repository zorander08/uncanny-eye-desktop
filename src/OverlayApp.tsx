import { useCallback, useEffect, useRef, useState } from 'react';
import { EyeCanvas } from './components/EyeCanvas';
import {
  EMOTION_LIST,
  EMOTIONS,
  EyeController,
  loadSavedConfig,
  type EmotionId,
  type EyeConfig,
} from './eye';

declare global {
  interface Window {
    __TAURI__?: {
      core?: { invoke?: (cmd: string, args?: Record<string, unknown>) => Promise<unknown> };
      event?: {
        listen?: (
          event: string,
          handler: (event: { payload: unknown }) => void,
        ) => Promise<() => void>;
      };
      window?: { getCurrentWindow?: () => { startDragging?: () => Promise<void> } };
    };
    __UNCANNY_EYE__?: Record<string, unknown>;
  }
}

type AgentCommand = {
  action?: string;
  [key: string]: unknown;
};

const tauriInvoke = (cmd: string, args?: Record<string, unknown>) =>
  window.__TAURI__?.core?.invoke?.(cmd, args);

function OverlayApp() {
  const [controller, setController] = useState<EyeController | null>(null);
  const [emotion, setEmotion] = useState<EmotionId>('neutral');
  const [intensity, setIntensity] = useState(0.9);
  const [menuOpen, setMenuOpen] = useState(false);
  const [connected, setConnected] = useState(false);
  const controllerRef = useRef<EyeController | null>(null);

  const reportState = useCallback((ctrl: EyeController) => {
    try {
      const cfg = ctrl.getConfig();
      void Promise.resolve(
        tauriInvoke('report_state', {
          state: {
            emotion: cfg.emotion,
            intensity: cfg.intensity,
            anatomy: cfg.anatomy,
            iris: cfg.iris,
            pupilShape: cfg.anatomyParams?.[cfg.anatomy]?.pupilShape ?? 'auto',
            renderMode: cfg.renderMode,
            light: cfg.light,
            paused: ctrl.isPaused(),
          },
        }),
      )
        .then(() => setConnected(true))
        .catch(() => {});
    } catch {
      /* host not available (plain browser dev mode) */
    }
  }, []);

  const applyCommand = useCallback((raw: unknown) => {
    const ctrl = controllerRef.current;
    if (!ctrl || !raw || typeof raw !== 'object') return;
    const cmd = raw as AgentCommand;
    try {
      switch (cmd.action) {
        case 'emotion': {
          const em = String(cmd.emotion || 'neutral') as EmotionId;
          const value =
            typeof cmd.intensity === 'number' ? cmd.intensity : ctrl.getConfig().intensity;
          ctrl.setEmotion(em, { intensity: value });
          break;
        }
        case 'intensity':
          if (typeof cmd.intensity === 'number') ctrl.setIntensity(cmd.intensity);
          break;
        case 'pulse_emotion': {
          const em = String(cmd.emotion || 'neutral') as EmotionId;
          ctrl.pulseEmotion(
            em,
            typeof cmd.strength === 'number' ? cmd.strength : 0.7,
            typeof cmd.decay_sec === 'number' ? cmd.decay_sec : 2.5,
          );
          break;
        }
        case 'gaze':
          ctrl.setTarget(
            typeof cmd.x === 'number' ? cmd.x : 0,
            typeof cmd.y === 'number' ? cmd.y : 0,
            { pin: cmd.pin !== false },
          );
          break;
        case 'blink':
          ctrl.blink({
            depth: typeof cmd.depth === 'number' ? cmd.depth : undefined,
            slow: typeof cmd.slow === 'number' ? cmd.slow : undefined,
            double: cmd.double === true,
          });
          break;
        case 'tear':
          ctrl.triggerTear();
          break;
        case 'startle':
          ctrl.startle(typeof cmd.intensity === 'number' ? cmd.intensity : 0.9);
          break;
        case 'poke':
          ctrl.poke();
          break;
        case 'reboot':
          ctrl.reboot();
          break;
        case 'reset':
          ctrl.reset();
          break;
        case 'menu':
          setMenuOpen((v) => !v);
          break;
        case 'command':
          if (typeof cmd.text === 'string') ctrl.executeCommand(cmd.text);
          break;
        case 'config':
          if (cmd.patch && typeof cmd.patch === 'object') {
            const patch = { ...(cmd.patch as Record<string, unknown>) };
            if (typeof patch.pupilShape === 'string') {
              ctrl.setAnatomyParams({
                pupilShape: patch.pupilShape as EyeConfig['anatomyParams']['entity']['pupilShape'],
              });
              delete patch.pupilShape;
            }
            if (typeof patch.paused === 'boolean') {
              ctrl.setPaused(patch.paused);
              delete patch.paused;
            }
            if (Object.keys(patch).length > 0) {
              ctrl.setConfig(patch as Partial<EyeConfig>);
            }
          }
          break;
        default:
          break;
      }
    } catch (err) {
      console.warn('[overlay] command failed', err);
    }
  }, []);

  useEffect(() => {
    let alive = true;
    let unlistenCommand: (() => void) | undefined;
    let unlistenClickThrough: (() => void) | undefined;
    let unsubscribe: (() => void) | undefined;
    let detachBridge: (() => void) | undefined;

    EyeController.create(loadSavedConfig() ?? undefined)
      .then((ctrl) => {
        if (!alive) {
          ctrl.dispose();
          return;
        }
        controllerRef.current = ctrl;
        detachBridge = ctrl.attachAgentBridge();
        setController(ctrl);
        const cfg = ctrl.getConfig();
        setEmotion(cfg.emotion);
        setIntensity(cfg.intensity);
        reportState(ctrl);

        unsubscribe = ctrl.subscribe((ev) => {
          if (ev.type === 'config') {
            setEmotion(ev.config.emotion);
            setIntensity(ev.config.intensity);
            reportState(ctrl);
          }
        });

        const t = window.__TAURI__;
        if (t?.event?.listen) {
          t.event
            .listen('agent-command', (ev) => applyCommand(ev.payload))
            .then((fn) => {
              if (alive) unlistenCommand = fn;
              else fn?.();
            })
            .catch(() => {});
          t.event
            .listen('click-through', () => {
              setMenuOpen(false);
            })
            .then((fn) => {
              if (alive) unlistenClickThrough = fn;
              else fn?.();
            })
            .catch(() => {});
        }
      })
      .catch((err) => console.error('[overlay] init failed', err));

    return () => {
      alive = false;
      unlistenCommand?.();
      unlistenClickThrough?.();
      unsubscribe?.();
      detachBridge?.();
      const ctrl = controllerRef.current;
      controllerRef.current = null;
      ctrl?.dispose();
    };
  }, [applyCommand, reportState]);

  const startDragging = useCallback(async () => {
    try {
      await window.__TAURI__?.window?.getCurrentWindow?.()?.startDragging?.();
    } catch {
      /* ignore */
    }
  }, []);

  const currentMeta = EMOTIONS[emotion];
  const menuRadiusPercent = 37;
  const total = EMOTION_LIST.length;

  return (
    <div
      className="eye-overlay-root"
      onMouseDown={(e) => {
        if (e.button !== 0) return;
        const target = e.target as HTMLElement | null;
        if (target?.closest('[data-no-drag]')) return;
        void startDragging();
      }}
      onContextMenu={(e) => {
        e.preventDefault();
        setMenuOpen((v) => !v);
      }}
      onDoubleClick={(e) => {
        const target = e.target as HTMLElement | null;
        if (target?.closest('[data-no-drag]')) return;
        void tauriInvoke('open_dashboard');
      }}
    >
      <style>{`
        html, body, #root { background: transparent !important; overflow: hidden !important; }
        .eye-overlay-root {
          position: fixed; inset: 0; user-select: none; overflow: hidden;
          font-family: ui-sans-serif, system-ui, -apple-system, 'Segoe UI', sans-serif;
        }
        .eye-mask {
          position: absolute; inset: -2%;
          -webkit-mask-image: radial-gradient(ellipse 68% 64% at 50% 50%, #000 54%, rgba(0,0,0,0.9) 67%, transparent 93%);
          mask-image: radial-gradient(ellipse 68% 64% at 50% 50%, #000 54%, rgba(0,0,0,0.9) 67%, transparent 93%);
        }
        .emotion-chip {
          position: absolute; transform: translate(-50%, -50%);
          max-width: 88px; padding: 3px 7px; border-radius: 999px;
          border: 1px solid rgba(255,255,255,0.16);
          background: rgba(8,10,16,0.78); color: #e7e7ee;
          font-size: 9px; line-height: 1.1; font-weight: 600;
          white-space: nowrap; overflow: hidden; text-overflow: ellipsis;
          backdrop-filter: blur(8px); cursor: pointer;
          transition: transform 0.14s ease, background 0.14s ease, border-color 0.14s ease;
          animation: chip-in 0.22s ease both;
        }
        .emotion-chip:hover { background: rgba(24,28,40,0.95); transform: translate(-50%, -50%) scale(1.08); }
        .overlay-tool {
          width: 30px; height: 30px; border-radius: 999px;
          border: 1px solid rgba(255,255,255,0.16);
          background: rgba(8,10,16,0.68); color: #d7d7e2;
          font-size: 13px; display: grid; place-items: center;
          cursor: pointer; backdrop-filter: blur(8px);
          transition: background 0.15s ease, color 0.15s ease;
        }
        .overlay-tool:hover { background: rgba(28,32,46,0.95); color: #fff; }
        @keyframes chip-in { from { opacity: 0; } to { opacity: 1; } }
        @media (prefers-reduced-motion: reduce) {
          .emotion-chip, .overlay-tool { transition: none; animation: none; }
        }
      `}</style>

      {controller ? (
        <div className="eye-mask">
          <EyeCanvas controller={controller} ariaStatus={`Эмоция: ${currentMeta?.label ?? emotion}`} />
        </div>
      ) : (
        <div className="absolute inset-0 grid place-items-center text-[11px] text-neutral-400">
          Инициализация глаза…
        </div>
      )}

      {controller && menuOpen && (
        <div className="absolute inset-0" data-no-drag>
          {EMOTION_LIST.map((em, i) => {
            const angle = -Math.PI / 2 + (i * Math.PI * 2) / total;
            const left = 50 + Math.cos(angle) * menuRadiusPercent;
            const top = 50 + Math.sin(angle) * menuRadiusPercent;
            const active = em.id === emotion;
            return (
              <button
                key={em.id}
                type="button"
                className="emotion-chip"
                data-no-drag
                title={`${em.en}${em.cue ? ` — ${em.cue}` : ''}`}
                aria-pressed={active}
                aria-label={em.en}
                style={{
                  left: `${left}%`,
                  top: `${top}%`,
                  borderColor: active ? em.accent : undefined,
                  color: active ? em.accent : undefined,
                  boxShadow: active ? `0 0 12px ${em.accent}55` : undefined,
                }}
                onClick={() => {
                  controller.setEmotion(em.id, { intensity });
                  setMenuOpen(false);
                }}
              >
                {em.label}
              </button>
            );
          })}
          <div
            className="pointer-events-none absolute left-1/2 top-[61%] -translate-x-1/2 rounded-full border border-white/10 bg-black/55 px-2.5 py-1 text-[9px] text-neutral-300 backdrop-blur"
          >
            {currentMeta?.en ?? emotion}
          </div>
        </div>
      )}

      <div
        className="absolute bottom-1.5 left-1/2 flex -translate-x-1/2 items-center gap-1.5"
        data-no-drag
      >
        <button
          type="button"
          className="overlay-tool"
          title="Колесо эмоций (ПКМ)"
          aria-label="Колесо эмоций"
          onClick={() => setMenuOpen((v) => !v)}
        >
          ✦
        </button>
        <button
          type="button"
          className="overlay-tool"
          title="Моргнуть"
          aria-label="Моргнуть"
          onClick={() => controller?.blink({ double: false })}
        >
          ◉
        </button>
        <button
          type="button"
          className="overlay-tool"
          title="Панель управления"
          aria-label="Панель управления"
          onClick={() => void tauriInvoke('open_dashboard')}
        >
          ⚙
        </button>
      </div>

      <div
        className="pointer-events-none absolute right-2.5 top-2.5 h-1.5 w-1.5 rounded-full"
        title={connected ? 'Agent API connected' : 'Agent API offline'}
        style={{
          background: connected ? '#6ee7b7' : 'rgba(255,255,255,0.25)',
          boxShadow: connected ? '0 0 8px #6ee7b7aa' : undefined,
        }}
      />
    </div>
  );
}

export default OverlayApp;
