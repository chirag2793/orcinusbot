/**
 * Uggla avatar types and palette.
 * Generated from avatar.json by build_all.py. Do not edit by hand.
 */
export const AVATAR_SHAPES = [
  "snowy", "tufts", "barn", "pygmy", "tawny", "moon", "pine", "shroom", "nest", "acorn", "lantern", "star",
] as const;

export const AVATAR_COLOR_IDS = [
  "abyss", "kelp", "coral", "sunset", "amber", "sand", "lagoon", "tide", "deep-blue", "urchin", "anemone", "fog",
] as const;

export const AVATAR_MOODS = [
  "idle", "thinking", "working", "needs-approval", "error",
] as const;

export type AvatarShape = (typeof AVATAR_SHAPES)[number];
export type AvatarColor = (typeof AVATAR_COLOR_IDS)[number];
export type AvatarMood = (typeof AVATAR_MOODS)[number];

/** What a bot stores. Nothing else is needed to draw its avatar. */
export type BotAvatar = {
  shape: AvatarShape;
  color: AvatarColor;
  mood: AvatarMood;
};

export type AvatarPaletteEntry = {
  name: string;
  hex: string;
  /** Light colors (Sand, Amber, Fog): navy outline on the silhouette and facial disc. */
  outline: boolean;
  /** Very dark colors (Abyss): light rim so the avatar never vanishes on dark backgrounds. */
  rim: boolean;
};

export const AVATAR_COLORS: Record<AvatarColor, AvatarPaletteEntry> = {
  "abyss": { name: "Abyss", hex: "#11161C", outline: false, rim: true },
  "kelp": { name: "Kelp", hex: "#2F6B3A", outline: false, rim: false },
  "coral": { name: "Coral", hex: "#FF5A5F", outline: false, rim: false },
  "sunset": { name: "Sunset", hex: "#FF7A2F", outline: false, rim: false },
  "amber": { name: "Amber", hex: "#F2A91B", outline: true, rim: false },
  "sand": { name: "Sand", hex: "#E8C77E", outline: true, rim: false },
  "lagoon": { name: "Lagoon", hex: "#14B8A6", outline: false, rim: false },
  "tide": { name: "Tide", hex: "#1E88E5", outline: false, rim: false },
  "deep-blue": { name: "Deep Blue", hex: "#1F3A93", outline: false, rim: false },
  "urchin": { name: "Urchin", hex: "#7C4DFF", outline: false, rim: false },
  "anemone": { name: "Anemone", hex: "#E84393", outline: false, rim: false },
  "fog": { name: "Fog", hex: "#9AA3AD", outline: true, rim: false },
};

export const AVATAR_SHAPE_META: ReadonlyArray<{ id: AvatarShape; name: string; description: string }> = [
  { id: "snowy", name: "Snowy", description: "plump round snowy owl: no tufts, speckled chest" },
  { id: "tufts", name: "Tufts", description: "long-eared owl: tall body, long upright ear tufts" },
  { id: "barn", name: "Barn", description: "barn owl: heart-shaped body with a heart-shaped facial disc" },
  { id: "pygmy", name: "Pygmy", description: "tiny owl standing: big round head on a small body with feet" },
  { id: "tawny", name: "Tawny", description: "tawny owl: round head flowing into folded wings and a streaked chest" },
  { id: "moon", name: "Moon", description: "moon-phase owl: a round body with a crescent bite taken out of the sky side" },
  { id: "pine", name: "Pine", description: "fir-tree owl: three feathery tiers, face on the lowest" },
  { id: "shroom", name: "Shroom", description: "forest toadstool owl: spotted cap for a head, short stem for a body" },
  { id: "nest", name: "Nest", description: "owl head in a woven twig nest" },
  { id: "acorn", name: "Acorn", description: "acorn owl: scaly cap with a stem over a round nut body" },
  { id: "lantern", name: "Lantern", description: "hanging lantern with an owl glowing inside the glass" },
  { id: "star", name: "Star", description: "chubby five-point night star with the owl face in the middle" },
];

export const AVATAR_TOKENS = {"cream": "#F4F1EA", "navy": "#0B2239", "eye": "#F5B63D", "pupil": "#0B2239", "beak": "#F5B63D"} as const;

export const AVATAR_DEFAULT: BotAvatar = { shape: "snowy", color: "tide", mood: "idle" };
