import React from "react";
import {
  AbsoluteFill,
  Easing,
  Img,
  interpolate,
  spring,
  staticFile,
  useCurrentFrame,
  useVideoConfig,
} from "remotion";

// 15 s product scene: the cat walks on the taskbar, the pointer opens the limits
// popup, usage climbs until the cat falls asleep, the limit resets and it gets petted.
export const DEMO_FRAMES = 450;

const C = {
  surface: "#202125",
  sunken: "#17181c",
  border: "#34363c",
  chip: "#2d2f35",
  tile: "#2a2c31",
  textPrimary: "#f1efe9",
  textBody: "#d9d7d2",
  textMuted: "#8b8f98",
  textChip: "#a9adb6",
  blue: "#4c8dff",
  amber: "#f0a92b",
  red: "#ef5a5a",
};

const SCALE = 3; // 64 px sprite drawn at 192 px
const TASKBAR_H = 72;
const TASKBAR_TOP = 1080 - TASKBAR_H;
const CAT_TOP = TASKBAR_TOP - 63 * SCALE; // feet (row 62) rest on the taskbar
const BREED = "gray_tabby";

const clamp = { extrapolateLeft: "clamp", extrapolateRight: "clamp" } as const;
const ease = Easing.inOut(Easing.cubic);

const lerpKeys = (f: number, input: number[], output: number[]) =>
  interpolate(f, input, output, { ...clamp, easing: ease });

// ---- Usage model (synthetic values, same shape as the app's demo snapshot) ----
const usageAt = (f: number) => {
  const reset = f >= 335;
  return {
    claudeSession: lerpKeys(f, [100, 135, 150, 272], [0, 23, 23, 31]),
    claudeWeekly: lerpKeys(f, [100, 135], [0, 13]),
    codexSession: lerpKeys(f, [105, 140, 150, 272], [0, 34, 34, 71]),
    codexWeekly: reset
      ? 0
      : lerpKeys(f, [105, 140, 150, 180, 200, 232, 250, 272], [0, 52, 52, 64, 64, 88, 88, 100]),
    agy: lerpKeys(f, [110, 145, 150, 272], [0, 41, 41, 47]),
  };
};

type Tiredness = "Normal" | "Cansado" | "Exausto" | "Dormindo";
const tirednessOf = (p: number): Tiredness =>
  p >= 100 ? "Dormindo" : p > 85 ? "Exausto" : p >= 60 ? "Cansado" : "Normal";
const toneOf = (p: number) => (p > 85 ? C.red : p >= 60 ? C.amber : C.blue);
const dotOf = (t: Tiredness) => (t === "Normal" ? C.blue : t === "Cansado" ? C.amber : C.red);

// ---- Cat ----
const catX = (f: number) => {
  if (f < 84) return interpolate(f, [0, 84], [380, 1240], clamp);
  if (f < 420) return 1240;
  return interpolate(f, [420, 450], [1240, 1340], clamp);
};

const catSprite = (f: number, t: Tiredness): string => {
  const walk = () => `walk${(Math.floor(f / 4) % 4) + 1}`;
  const sleep = () => (Math.floor(f / 22) % 2 === 0 ? "sleep1" : "sleep2");
  if (f < 84) return walk();
  if (f < 90) return "idle_normal";
  if (f < 290) {
    if (t === "Dormindo") return sleep();
    return { Normal: "sit_normal", Cansado: "sit_tired", Exausto: "sit_exhausted" }[t];
  }
  if (f < 345) return sleep();
  if (f < 378) return "idle_normal";
  if (f < 420) return Math.floor((f - 378) / 9) % 2 === 0 ? "pet1" : "pet2";
  return walk();
};

const Sprite: React.FC<{ name: string; size: number; style?: React.CSSProperties }> = ({
  name,
  size,
  style,
}) => (
  <Img
    src={staticFile(`sprites/${BREED}_${name}.png`)}
    style={{ width: size, height: size, imageRendering: "pixelated", ...style }}
  />
);

// 28x28 face crop at (33, 13) of the idle sprite, as the popup avatar draws it.
const Face: React.FC<{ px: number }> = ({ px }) => (
  <div style={{ width: 28 * px, height: 28 * px, overflow: "hidden", position: "relative" }}>
    <Sprite
      name="idle_normal"
      size={64 * px}
      style={{ position: "absolute", left: -33 * px, top: -13 * px }}
    />
  </div>
);

// ---- Pointer ----
const Cursor: React.FC<{ x: number; y: number; press: number; opacity: number }> = ({
  x,
  y,
  press,
  opacity,
}) => (
  <svg
    width={36}
    height={52}
    viewBox="0 0 12 19"
    style={{
      position: "absolute",
      left: x,
      top: y,
      opacity,
      transform: `scale(${1 - press * 0.15})`,
      transformOrigin: "0 0",
      filter: "drop-shadow(0 2px 3px rgba(0,0,0,.45))",
    }}
  >
    <path
      d="M0.5 0.5 L0.5 15.5 L4.2 12.1 L6.6 17.8 L8.9 16.8 L6.6 11.3 L11.4 11.3 Z"
      fill="#fff"
      stroke="#111"
      strokeWidth={1}
      strokeLinejoin="round"
    />
  </svg>
);

const cursorAt = (f: number) => {
  const keys = [40, 88, 290, 318, 360, 375, 420, 450];
  const xs = [1840, 1392, 1392, 1700, 1700, 1384, 1384, 1660];
  const ys = [380, 896, 896, 690, 690, 902, 902, 770];
  return {
    x: lerpKeys(f, keys, xs),
    y: lerpKeys(f, keys, ys),
    opacity: interpolate(f, [40, 48], [0, 1], clamp),
    press: interpolate(f, [376, 379, 383], [0, 1, 0], clamp),
  };
};

// ---- Popup ----
const Bar: React.FC<{ value: number }> = ({ value }) => (
  <div style={{ height: 5, borderRadius: 3, background: C.border, overflow: "hidden" }}>
    <div style={{ width: `${value}%`, height: "100%", borderRadius: 3, background: toneOf(value) }} />
  </div>
);

const Metric: React.FC<{ label: string; reset: string; value: number }> = ({
  label,
  reset,
  value,
}) => (
  <div style={{ marginTop: 10 }}>
    <div style={{ display: "flex", alignItems: "baseline", marginBottom: 7 }}>
      <span style={{ fontSize: 13, color: C.textBody, flex: 1 }}>{label}</span>
      <span style={{ fontSize: 12, color: C.textMuted, marginRight: 14 }}>{reset}</span>
      <span
        style={{
          fontSize: 12.5,
          fontWeight: 700,
          width: 34,
          textAlign: "right",
          color: value > 85 ? C.red : C.textPrimary,
          fontVariantNumeric: "tabular-nums",
        }}
      >
        {Math.round(value)}%
      </span>
    </div>
    <Bar value={value} />
  </div>
);

const Provider: React.FC<{ name: string; plan: string; first?: boolean; children: React.ReactNode }> = ({
  name,
  plan,
  first,
  children,
}) => (
  <div style={{ borderTop: `1px solid ${C.border}`, paddingTop: 14, marginTop: first ? 14 : 16 }}>
    <div style={{ display: "flex", alignItems: "center" }}>
      <span style={{ fontSize: 14, fontWeight: 600, color: C.textPrimary }}>{name}</span>
      <span
        style={{
          marginLeft: 8,
          fontSize: 11,
          color: C.textChip,
          background: C.chip,
          borderRadius: 4,
          padding: "2px 6px",
        }}
      >
        {plan}
      </span>
      <span style={{ marginLeft: "auto", fontSize: 12.5, color: C.textMuted }}>Abrir ↗</span>
    </div>
    {children}
  </div>
);

const Popup: React.FC<{ f: number }> = ({ f }) => {
  const u = usageAt(f);
  const values = [u.claudeSession, u.claudeWeekly, u.codexSession, u.codexWeekly, u.agy];
  const max = Math.max(...values);
  const t = tirednessOf(max);
  const pct = Math.round(max);
  const status =
    max >= 60 ? `${t} · Codex semanal em ${pct}%` : `${t} · maior uso: Codex em ${pct}%`;

  return (
    <div
      style={{
        width: 340,
        background: C.surface,
        border: `1px solid ${C.border}`,
        borderRadius: 12,
        padding: "16px 16px 18px",
        boxShadow: "0 24px 60px rgba(0,0,0,.45)",
        fontFamily: "Inter",
        color: C.textPrimary,
      }}
    >
      <div style={{ display: "flex", alignItems: "center" }}>
        <span style={{ fontSize: 11, fontWeight: 700, letterSpacing: "0.3em" }}>TOKENKITTY</span>
        <span style={{ marginLeft: "auto", fontSize: 11, color: C.textMuted }}>atualizado agora</span>
      </div>
      <div style={{ display: "flex", alignItems: "center", marginTop: 14 }}>
        <div
          style={{
            position: "relative",
            width: 64,
            height: 64,
            borderRadius: 10,
            background: C.tile,
            display: "grid",
            placeItems: "center",
          }}
        >
          <Face px={2} />
          <div
            style={{
              position: "absolute",
              right: -6,
              top: -6,
              width: 22,
              height: 22,
              borderRadius: 11,
              background: C.blue,
              display: "grid",
              placeItems: "center",
              border: `2px solid ${C.surface}`,
            }}
          >
            <svg width={11} height={11} viewBox="0 0 12 12">
              <path d="M2 10 L2.6 7.6 L8.2 2 L10 3.8 L4.4 9.4 Z" fill="none" stroke="#fff" strokeWidth={1.4} strokeLinejoin="round" />
            </svg>
          </div>
        </div>
        <div style={{ marginLeft: 12 }}>
          <div style={{ fontSize: 16, fontWeight: 600 }}>Mingau</div>
          <div style={{ fontSize: 12.5, color: C.textMuted, marginTop: 2 }}>Cinza rajado</div>
          <div style={{ display: "flex", alignItems: "center", marginTop: 4 }}>
            <span style={{ width: 7, height: 7, borderRadius: 4, background: dotOf(t), marginRight: 7 }} />
            <span style={{ fontSize: 12.5, color: C.textBody, fontVariantNumeric: "tabular-nums", whiteSpace: "nowrap" }}>{status}</span>
          </div>
        </div>
      </div>
      <Provider name="Claude" plan="Pro" first>
        <Metric label="Sessão de 5 horas" reset="Reseta 16:50" value={u.claudeSession} />
        <Metric label="Semanal" reset="Reseta sex 09:00" value={u.claudeWeekly} />
      </Provider>
      <Provider name="Codex" plan="Plus">
        <Metric label="Sessão de 5 horas" reset="Reseta 18:10" value={u.codexSession} />
        <Metric label="Semanal" reset="Reseta seg 11:00" value={u.codexWeekly} />
      </Provider>
      <Provider name="Antigravity" plan="Pro">
        <Metric label="Cota do modelo" reset="Reseta 15:20" value={u.agy} />
      </Provider>
    </div>
  );
};

// ---- Taskbar ----
const Taskbar: React.FC<{ f: number }> = ({ f }) => {
  const reset = f >= 335;
  const flash = interpolate(f, [335, 340, 375], [0, 1, 0], clamp);
  return (
    <div
      style={{
        position: "absolute",
        left: 0,
        right: 0,
        top: TASKBAR_TOP,
        height: TASKBAR_H,
        background: "rgba(30,31,36,.96)",
        borderTop: "1px solid rgba(255,255,255,.06)",
        display: "flex",
        alignItems: "center",
        justifyContent: "center",
        gap: 14,
      }}
    >
      {[C.blue, "#3a3d46", "#3a3d46", "#3a3d46", "#3a3d46", "#3a3d46"].map((bg, i) => (
        <div key={i} style={{ width: 44, height: 44, borderRadius: 10, background: bg }} />
      ))}
      <div
        style={{
          position: "absolute",
          right: 28,
          display: "flex",
          alignItems: "center",
          gap: 18,
          fontFamily: "Inter",
          color: C.textBody,
        }}
      >
        <Img src={staticFile("icon.svg")} style={{ width: 28, height: 28 }} />
        <div
          style={{
            textAlign: "right",
            fontSize: 15,
            lineHeight: 1.35,
            padding: "4px 10px",
            borderRadius: 8,
            background: `rgba(76,141,255,${0.35 * flash})`,
            fontVariantNumeric: "tabular-nums",
          }}
        >
          <div style={{ fontWeight: 500 }}>{reset ? "11:00" : "10:59"}</div>
          <div style={{ color: C.textMuted }}>14/12/2026</div>
        </div>
      </div>
    </div>
  );
};

export const DesktopDemo: React.FC = () => {
  const f = useCurrentFrame();
  const { fps } = useVideoConfig();

  const u = usageAt(f);
  const t = tirednessOf(Math.max(u.claudeSession, u.claudeWeekly, u.codexSession, u.codexWeekly, u.agy));
  const x = catX(f);
  const sprite = catSprite(f, t);
  const cur = cursorAt(f);

  const open = spring({ frame: f - 94, fps, config: { damping: 18, stiffness: 160 } });
  const close = interpolate(f, [290, 302], [1, 0], clamp);
  const popup = Math.min(open, close);
  const popupScale = 1.45;
  const catCenter = x + 32 * SCALE;

  return (
    <AbsoluteFill
      style={{
        background:
          "radial-gradient(120% 90% at 18% 0%, #34406a 0%, #232a45 45%, #171a28 100%)",
        fontFamily: "Inter",
        overflow: "hidden",
      }}
    >
      {f < 302 && (
        <div
          style={{
            position: "absolute",
            left: catCenter - 170,
            bottom: 1080 - (CAT_TOP + 26),
            transform: `translateY(${(1 - popup) * 24}px) scale(${popupScale * (0.94 + 0.06 * popup)})`,
            transformOrigin: "50% 100%",
            opacity: popup,
          }}
        >
          <Popup f={f} />
        </div>
      )}
      <Taskbar f={f} />
      <Sprite
        name={sprite}
        size={64 * SCALE}
        style={{ position: "absolute", left: x, top: CAT_TOP }}
      />
      <Cursor {...cur} />
    </AbsoluteFill>
  );
};
