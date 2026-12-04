import React from 'react';

// Bối cảnh vẽ bằng SVG, co giãn theo khung hình bất kỳ (dọc 9:16 hay ngang 16:9). Không dùng ảnh nên không tốn credit.

export type BackgroundKind = 'plain' | 'classroom' | 'park';

/** Đường nền nơi chân nhân vật đứng (px, tính từ trên xuống). */
export const floorY = (height: number) => Math.round(height * 0.8);

/** Giá trị `top` để chân nhân vật (width px) chạm đường nền. Nhân vật cao width*1.9, chân ở khoảng 94% chiều cao. */
export const standTop = (height: number, charWidth: number) => Math.round(floorY(height) - charWidth * 1.9 * 0.94);

export const Background: React.FC<{kind?: BackgroundKind; width: number; height: number; tint?: string}> = ({kind = 'plain', width: w, height: h, tint = '#DFF5EA'}) => {
  const fy = floorY(h);
  const planks = Array.from({length: 7}, (_, i) => fy + ((h - fy) * (i + 1)) / 8);
  return (
    <svg width={w} height={h} viewBox={`0 0 ${w} ${h}`} style={{display: 'block'}}>
      <defs>
        <linearGradient id="bg-plain" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#ffffff" />
          <stop offset="1" stopColor={tint} />
        </linearGradient>
        <linearGradient id="bg-wall" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#FFF6E2" />
          <stop offset="1" stopColor="#FFE5B4" />
        </linearGradient>
        <linearGradient id="bg-sky" x1="0" y1="0" x2="0" y2="1">
          <stop offset="0" stopColor="#B9E4FF" />
          <stop offset="1" stopColor="#EAF8FF" />
        </linearGradient>
      </defs>

      {kind === 'plain' && (
        <>
          <rect width={w} height={h} fill="url(#bg-plain)" />
          <circle cx={w * 0.12} cy={h * 0.14} r={Math.min(w, h) * 0.16} fill="#fff" opacity={0.55} />
          <circle cx={w * 0.9} cy={h * 0.3} r={Math.min(w, h) * 0.1} fill="#fff" opacity={0.45} />
          <ellipse cx={w / 2} cy={fy + 8} rx={w * 0.42} ry={h * 0.025} fill="#000" opacity={0.06} />
        </>
      )}

      {kind === 'classroom' && (
        <>
          <rect width={w} height={h} fill="url(#bg-wall)" />
          {/* bảng xanh */}
          <rect x={w * 0.12} y={h * 0.08} width={w * 0.76} height={h * 0.3} rx={14} fill="#8B5E34" />
          <rect x={w * 0.135} y={h * 0.095} width={w * 0.73} height={h * 0.27} rx={8} fill="#2F5D50" />
          <g stroke="#E8F3EE" strokeWidth={Math.max(3, w * 0.004)} strokeLinecap="round" opacity={0.75}>
            <line x1={w * 0.2} y1={h * 0.15} x2={w * 0.55} y2={h * 0.15} />
            <line x1={w * 0.2} y1={h * 0.2} x2={w * 0.75} y2={h * 0.2} />
            <line x1={w * 0.2} y1={h * 0.25} x2={w * 0.45} y2={h * 0.25} />
          </g>
          <rect x={w * 0.12} y={h * 0.385} width={w * 0.76} height={h * 0.012} rx={6} fill="#6F4A28" />
          {/* đồng hồ */}
          <circle cx={w * 0.9} cy={h * 0.06} r={Math.min(w, h) * 0.035} fill="#fff" stroke="#8B5E34" strokeWidth={5} />
          <path d={`M${w * 0.9} ${h * 0.06} L${w * 0.9} ${h * 0.045} M${w * 0.9} ${h * 0.06} L${w * 0.912} ${h * 0.063}`} stroke="#333" strokeWidth={4} strokeLinecap="round" />
          {/* sàn gỗ */}
          <rect y={fy} width={w} height={h - fy} fill="#C99A63" />
          {planks.map((y) => (
            <line key={y} x1={0} y1={y} x2={w} y2={y} stroke="#B2824C" strokeWidth={3} />
          ))}
          <rect y={fy - 6} width={w} height={10} fill="#8B5E34" />
        </>
      )}

      {kind === 'park' && (
        <>
          <rect width={w} height={h} fill="url(#bg-sky)" />
          <circle cx={w * 0.82} cy={h * 0.12} r={Math.min(w, h) * 0.07} fill="#FFD84D" />
          <g fill="#fff" opacity={0.92}>
            <ellipse cx={w * 0.2} cy={h * 0.1} rx={w * 0.12} ry={h * 0.025} />
            <ellipse cx={w * 0.29} cy={h * 0.085} rx={w * 0.08} ry={h * 0.025} />
            <ellipse cx={w * 0.62} cy={h * 0.2} rx={w * 0.1} ry={h * 0.02} />
          </g>
          <path d={`M0 ${fy} C${w * 0.2} ${fy - h * 0.12} ${w * 0.4} ${fy - h * 0.02} ${w * 0.6} ${fy - h * 0.1} C${w * 0.8} ${fy - h * 0.16} ${w * 0.9} ${fy - h * 0.04} ${w} ${fy - h * 0.08} L${w} ${fy} Z`} fill="#9ED98F" />
          {/* cây */}
          <rect x={w * 0.06} y={fy - h * 0.22} width={w * 0.04} height={h * 0.22} rx={8} fill="#8B5E34" />
          <circle cx={w * 0.08} cy={fy - h * 0.26} r={Math.min(w, h) * 0.12} fill="#4FB26A" />
          <circle cx={w * 0.14} cy={fy - h * 0.22} r={Math.min(w, h) * 0.08} fill="#5CC277" />
          <circle cx={w * 0.03} cy={fy - h * 0.22} r={Math.min(w, h) * 0.08} fill="#5CC277" />
          {/* cỏ */}
          <rect y={fy} width={w} height={h - fy} fill="#7CCB6B" />
          <rect y={fy} width={w} height={h * 0.018} fill="#92D882" />
          {[0.12, 0.3, 0.52, 0.74, 0.9].map((x, i) => (
            <circle key={x} cx={w * x} cy={fy + (h - fy) * (0.3 + 0.18 * (i % 3))} r={Math.max(5, w * 0.008)} fill={i % 2 ? '#FFD23F' : '#FF8FA3'} />
          ))}
        </>
      )}
    </svg>
  );
};
