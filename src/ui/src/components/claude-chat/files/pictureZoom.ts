export interface Size {
  width: number;
  height: number;
}

/** How a picture lies in the viewer: its scale, and how far its middle is
 *  from the middle of the viewer. */
export interface Placement {
  scale: number;
  x: number;
  y: number;
}

const MAX_SCALE = 8;
/** One turn of the wheel, one press of a button. */
export const ZOOM_STEP = 1.25;

export function fitScale(picture: Size, room: Size): number {
  if (!picture.width || !picture.height || !room.width || !room.height) return 1;
  return Math.min(1, room.width / picture.width, room.height / picture.height);
}

export const fitted = (picture: Size, room: Size): Placement => ({
  scale: fitScale(picture, room),
  x: 0,
  y: 0,
});

const within = (value: number, limit: number) => Math.min(limit, Math.max(-limit, value)) || 0;

/** Never past its own edges, and in the middle where there is room. */
export function kept(place: Placement, picture: Size, room: Size): Placement {
  const spare = (length: number, space: number) => Math.max(0, (length * place.scale - space) / 2);
  return {
    scale: place.scale,
    x: within(place.x, spare(picture.width, room.width)),
    y: within(place.y, spare(picture.height, room.height)),
  };
}

/** Zoom while the point under the pointer stays where it is. `at` is measured
 *  from the middle of the viewer. */
export function zoomed(
  place: Placement,
  scale: number,
  picture: Size,
  room: Size,
  at: { x: number; y: number } = { x: 0, y: 0 },
): Placement {
  const next = Math.min(MAX_SCALE, Math.max(fitScale(picture, room), scale));
  const grown = next / place.scale;
  return kept(
    { scale: next, x: at.x - (at.x - place.x) * grown, y: at.y - (at.y - place.y) * grown },
    picture,
    room,
  );
}
