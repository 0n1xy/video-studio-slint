import React from 'react';
import {useCurrentFrame} from 'remotion';

// Nhân vật vẽ bằng SVG: khuôn mặt, thân hình định nghĩa MỘT lần ở đây nên không bao giờ lệch giữa các cảnh.
// Chỉ biểu cảm, tư thế, miệng (khớp lời đọc) và màu sắc là thay đổi qua props.

export type Expression = 'neutral' | 'happy' | 'surprised' | 'sad' | 'thinking';
export type Pose = 'idle' | 'wave' | 'point' | 'think' | 'cheer' | 'talk';
export type HairStyle = 'short' | 'bun' | 'long';

export type CharacterProps = {
  pose?: Pose;
  expression?: Expression;
  /** Độ mở miệng 0..1 (từ useMouth). Bỏ trống hoặc gần 0 thì dùng miệng của biểu cảm. */
  mouth?: number;
  skin?: string;
  hair?: string;
  hairStyle?: HairStyle;
  /** Màu áo */
  outfit?: string;
  /** Màu cổ áo / điểm nhấn */
  accent?: string;
  pants?: string;
  /** Lật ngang nhân vật (nhìn sang trái) */
  flip?: boolean;
  /** Chiều rộng hiển thị (px); chiều cao = width * 1.9. Chân nhân vật nằm sát đáy khung. */
  width?: number;
  /** Tự chớp mắt và nhún nhẹ khi thở (mặc định bật) */
  alive?: boolean;
  style?: React.CSSProperties;
};

const INK = '#2B2230';
const UPPER = 85;
const FORE = 85;

type Angles = {L: [number, number]; R: [number, number]};

// [góc cánh tay trên, góc cẳng tay thêm]; 0 = buông xuống, 90 = giang ngang, 180 = giơ thẳng lên (hướng ra ngoài)
function poseAngles(pose: Pose, t: number): Angles {
  switch (pose) {
    case 'wave':
      return {L: [12, 8], R: [112, 55 + Math.sin(t * 9) * 22]};
    case 'point':
      return {L: [12, 8], R: [88, 6]};
    case 'think':
      return {L: [12, 8], R: [137, 121 + Math.sin(t * 2) * 2]}; // bàn tay chạm cằm (giải hai khớp tay)
    case 'cheer':
      return {L: [146 + Math.sin(t * 8) * 6, 12], R: [146 - Math.sin(t * 8) * 6, 12]}; // giơ hai tay hình chữ V, không che mặt
    case 'talk':
      return {L: [16, 10 + Math.sin(t * 3) * 4], R: [50 + Math.sin(t * 3) * 8, 55 + Math.sin(t * 4.4) * 18]};
    default:
      return {L: [12, 8 + Math.sin(t * 2) * 2], R: [12, 8 + Math.sin(t * 2 + 1) * 2]};
  }
}

const Arm: React.FC<{side: 'L' | 'R'; ua: number; fa: number; skin: string; sleeve: string}> = ({side, ua, fa, skin, sleeve}) => {
  const sx = side === 'L' ? 150 : 250;
  const sign = side === 'L' ? 1 : -1; // SVG: xoay dương = chiều kim đồng hồ; tay trái (bên trái màn hình) ra ngoài là xoay dương
  return (
    <g transform={`translate(${sx} 372) rotate(${sign * ua})`}>
      <line x1={0} y1={0} x2={0} y2={UPPER} stroke={sleeve} strokeWidth={36} strokeLinecap="round" />
      <g transform={`translate(0 ${UPPER}) rotate(${sign * fa})`}>
        <line x1={0} y1={0} x2={0} y2={FORE} stroke={skin} strokeWidth={26} strokeLinecap="round" />
        <circle cx={0} cy={FORE + 6} r={17} fill={skin} />
      </g>
    </g>
  );
};

const Eyes: React.FC<{expression: Expression; blinking: boolean}> = ({expression, blinking}) => {
  const xs = [160, 240];
  if (blinking || expression === 'happy') {
    return (
      <g stroke={INK} strokeWidth={6} strokeLinecap="round" fill="none">
        {xs.map((x) => (expression === 'happy' && !blinking ? <path key={x} d={`M${x - 17} 216 Q${x} 192 ${x + 17} 216`} /> : <path key={x} d={`M${x - 17} 214 L${x + 17} 214`} />))}
      </g>
    );
  }
  const big = expression === 'surprised';
  const px = expression === 'thinking' ? 5 : 0;
  const py = expression === 'thinking' ? -6 : expression === 'sad' ? 4 : 0;
  return (
    <g>
      {xs.map((x) => (
        <g key={x}>
          <ellipse cx={x} cy={212} rx={big ? 21 : 17} ry={big ? 25 : 20} fill="#fff" stroke="#E8DDE0" strokeWidth={1.5} />
          <circle cx={x + px} cy={212 + py} r={big ? 6.5 : 10} fill={INK} />
          <circle cx={x + px + 3} cy={212 + py - 3} r={3} fill="#fff" />
        </g>
      ))}
    </g>
  );
};

const Brows: React.FC<{expression: Expression}> = ({expression}) => {
  const p: Record<Expression, [string, string]> = {
    neutral: ['M142 182 Q160 174 178 182', 'M222 182 Q240 174 258 182'],
    happy: ['M142 176 Q160 166 178 176', 'M222 176 Q240 166 258 176'],
    surprised: ['M140 168 Q160 154 180 168', 'M220 168 Q240 154 260 168'],
    sad: ['M142 190 L178 176', 'M222 176 L258 190'],
    thinking: ['M142 176 Q160 164 178 176', 'M222 186 L258 182'],
  };
  return (
    <g stroke={INK} strokeWidth={6} strokeLinecap="round" fill="none">
      <path d={p[expression][0]} />
      <path d={p[expression][1]} />
    </g>
  );
};

const Mouth: React.FC<{expression: Expression; open?: number}> = ({expression, open}) => {
  if (open !== undefined && open > 0.08) {
    const m = Math.min(1, open);
    const rx = 12 + 11 * m;
    const ry = 3 + 20 * m;
    return (
      <g>
        <ellipse cx={200} cy={264} rx={rx} ry={ry} fill="#7A1F2B" />
        <ellipse cx={200} cy={264 + ry * 0.45} rx={rx * 0.6} ry={ry * 0.4} fill="#E8737F" />
      </g>
    );
  }
  switch (expression) {
    case 'happy':
      return (
        <g>
          <path d="M172 254 Q200 296 228 254 Z" fill="#7A1F2B" />
          <path d="M184 272 Q200 282 216 272 Q200 266 184 272 Z" fill="#E8737F" />
        </g>
      );
    case 'surprised':
      return <ellipse cx={200} cy={268} rx={11} ry={15} fill="#7A1F2B" />;
    case 'sad':
      return <path d="M184 272 Q200 256 216 272" stroke={INK} strokeWidth={6} strokeLinecap="round" fill="none" />;
    case 'thinking':
      return <path d="M186 268 Q204 270 218 262" stroke={INK} strokeWidth={6} strokeLinecap="round" fill="none" />;
    default:
      return <path d="M182 262 Q200 274 218 262" stroke={INK} strokeWidth={6} strokeLinecap="round" fill="none" />;
  }
};

export const Character: React.FC<CharacterProps> = ({
  pose = 'idle',
  expression = 'neutral',
  mouth,
  skin = '#F6C9A0',
  hair = '#3B2A20',
  hairStyle = 'short',
  outfit = '#2E9E6B',
  accent = '#FFD23F',
  pants = '#35495E',
  flip = false,
  width = 400,
  alive = true,
  style,
}) => {
  const frame = useCurrentFrame();
  const t = frame / 30;
  const bob = alive ? Math.sin(t * 2.2) * 3 : 0;
  const blinking = alive && frame % 130 > 124;
  const a = poseAngles(pose, t);
  const armsOverHead = pose === 'think' || pose === 'cheer';
  const arms = (
    <>
      <Arm side="L" ua={a.L[0]} fa={a.L[1]} skin={skin} sleeve={outfit} />
      <Arm side="R" ua={a.R[0]} fa={a.R[1]} skin={skin} sleeve={outfit} />
    </>
  );
  return (
    <svg viewBox="0 0 400 760" width={width} height={(width * 760) / 400} style={{display: 'block', overflow: 'visible', ...style}}>
      <g transform={flip ? 'translate(400 0) scale(-1 1)' : undefined}>
        <ellipse cx={200} cy={724} rx={96} ry={12} fill="#000" opacity={0.14} />
        <g transform={`translate(0 ${bob})`}>
          {/* tóc sau (tóc dài) */}
          {hairStyle === 'long' && <path d="M96 180 C78 300 88 420 130 446 L270 446 C312 420 322 300 304 180 Z" fill={hair} />}
          {/* chân */}
          <rect x={160} y={520} width={36} height={176} rx={18} fill={pants} />
          <rect x={204} y={520} width={36} height={176} rx={18} fill={pants} />
          <ellipse cx={176} cy={702} rx={32} ry={15} fill={INK} />
          <ellipse cx={224} cy={702} rx={32} ry={15} fill={INK} />
          {/* thân */}
          <rect x={138} y={326} width={124} height={218} rx={50} fill={outfit} />
          <rect x={138} y={332} width={124} height={24} rx={12} fill={accent} opacity={0.95} />
          <rect x={138} y={500} width={124} height={14} fill={pants} opacity={0.35} />
          {/* tay phía sau đầu khi bình thường */}
          {!armsOverHead && arms}
          {/* cổ + tai + đầu */}
          <rect x={180} y={286} width={40} height={56} rx={14} fill={skin} />
          <circle cx={101} cy={216} r={17} fill={skin} />
          <circle cx={299} cy={216} r={17} fill={skin} />
          <circle cx={200} cy={205} r={100} fill={skin} />
          {/* tóc trước */}
          <path d="M100 196 C96 118 148 92 200 92 C256 92 304 122 300 196 C286 160 256 138 200 138 C150 138 116 160 100 196 Z" fill={hair} />
          {hairStyle === 'bun' && <circle cx={200} cy={74} r={34} fill={hair} />}
          {hairStyle === 'bun' && <rect x={176} y={96} width={48} height={10} rx={5} fill={accent} />}
          {/* mặt */}
          <circle cx={132} cy={246} r={16} fill="#FF8FA3" opacity={0.35} />
          <circle cx={268} cy={246} r={16} fill="#FF8FA3" opacity={0.35} />
          <Brows expression={expression} />
          <Eyes expression={expression} blinking={blinking} />
          <path d="M196 240 Q200 246 204 240" stroke="#D9A57E" strokeWidth={4} strokeLinecap="round" fill="none" />
          <Mouth expression={expression} open={mouth} />
          {/* tay giơ lên (vẽ sau đầu để không bị che) */}
          {armsOverHead && arms}
        </g>
      </g>
    </svg>
  );
};
