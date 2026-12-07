/**
 * OrcinusBot avatar types and palette.
 * Generated from avatar.json — regenerate with build_bundle.py.
 */
export const AVATAR_SHAPES = [
  "pebble", "fin", "fluke", "wave", "bubble", "iceberg", "splash", "shell", "drop", "kelp", "reef", "pod",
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

export type AvatarPaletteEntry = {
  name: string;
  hex: string;
  /** True for Sand, Amber, and Fog — set --patch-outline on the sprite. */
  patchOutline: boolean;
};

/** Color id → hex and whether the eye-patch outline should be on. */
export const AVATAR_COLORS: Record<AvatarColor, AvatarPaletteEntry> = {
  "abyss": { name: "Abyss", hex: "#11161C", patchOutline: false },
  "kelp": { name: "Kelp", hex: "#2F6B3A", patchOutline: false },
  "coral": { name: "Coral", hex: "#FF5A5F", patchOutline: false },
  "sunset": { name: "Sunset", hex: "#FF7A2F", patchOutline: false },
  "amber": { name: "Amber", hex: "#F2A91B", patchOutline: true },
  "sand": { name: "Sand", hex: "#E8C77E", patchOutline: true },
  "lagoon": { name: "Lagoon", hex: "#14B8A6", patchOutline: false },
  "tide": { name: "Tide", hex: "#1E88E5", patchOutline: false },
  "deep-blue": { name: "Deep Blue", hex: "#1F3A93", patchOutline: false },
  "urchin": { name: "Urchin", hex: "#7C4DFF", patchOutline: false },
  "anemone": { name: "Anemone", hex: "#E84393", patchOutline: false },
  "fog": { name: "Fog", hex: "#9AA3AD", patchOutline: true },
};

export const AVATAR_SHAPE_META: ReadonlyArray<{
  id: AvatarShape;
  name: string;
  description: string;
}> = [
  { id: "pebble", name: "Pebble", description: "smooth, slightly lopsided river stone" },
  { id: "fin", name: "Fin", description: "round body with a swept-back dorsal fin" },
  { id: "fluke", name: "Fluke", description: "a whale tail rising from the water: notched top, swept tips, narrow stalk" },
  { id: "wave", name: "Wave", description: "curling wave crest with foam tip" },
  { id: "bubble", name: "Bubble", description: "perfect round body with a floating highlight bubble" },
  { id: "iceberg", name: "Iceberg", description: "soft faceted peak, tip above the waterline" },
  { id: "splash", name: "Splash", description: "round pool topped by a crown of three droplets" },
  { id: "shell", name: "Shell", description: "scalloped clam fan with ribbed edge" },
  { id: "drop", name: "Drop", description: "classic water drop, tip pointing up" },
  { id: "kelp", name: "Kelp", description: "tall ruffled blade with wavy edges and a pointed tip" },
  { id: "reef", name: "Reef", description: "knobbly coral head with bumpy lobes" },
  { id: "pod", name: "Pod", description: "three friends clustered; the biggest wears the face" },
];

export const AVATAR_DEFAULT = {
  shape: "fin" as AvatarShape,
  color: "tide" as AvatarColor,
  mood: "idle" as AvatarMood,
};
