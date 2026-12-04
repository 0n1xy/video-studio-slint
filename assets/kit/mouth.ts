import {useCurrentFrame} from 'remotion';

// Khớp miệng nhân vật với lời đọc: tts.py sinh file <tên>.mouth.json cạnh file wav,
// gồm độ mở miệng 0..1 theo từng 1/30 giây (tính từ độ to của giọng đọc).

export type MouthTrack = {fps: number; values: number[]};

/** Độ mở miệng tại frame (tính từ lúc lời đọc bắt đầu). Hết file thì trả 0 (miệng đóng). */
export function mouthAt(track: MouthTrack | undefined, frame: number, videoFps = 30): number | undefined {
  if (!track || frame < 0) return undefined;
  return track.values[Math.floor((frame / videoFps) * track.fps)] ?? 0;
}

/**
 * Dùng bên trong <Sequence> bắt đầu cùng lúc với <Audio> của câu đó
 * (useCurrentFrame trong Sequence đã tính từ 0 của Sequence).
 *   const mouth = useMouth(track);  <Character mouth={mouth} />
 */
export function useMouth(track: MouthTrack | undefined, videoFps = 30): number | undefined {
  return mouthAt(track, useCurrentFrame(), videoFps);
}
