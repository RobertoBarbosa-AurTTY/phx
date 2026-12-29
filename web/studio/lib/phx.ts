import { createContext } from "react";
import { PALETTES, type Palette } from "./tokens";

/**
 * The editor's own colors: phx's "onyx" (web/src/app/globals.css). The screen being designed keeps the
 * theme chosen for it, which travels in ScreenColors to the swatches of the panels.
 */
export const PHX: Palette = {
  key: "phx",
  label: "phx",
  primary: "#d97757",
  onPrimary: "#0f1117",
  primaryContainer: "#3d2a25",
  onPrimaryContainer: "#f4b8a2",
  inversePrimary: "#8f4a33",
  secondary: "#8b93a3",
  secondaryContainer: "#232736",
  onSecondaryContainer: "#f3f4f6",
  tertiaryContainer: "#273248",
  onTertiaryContainer: "#c9d7f8",
  surface: "#151821",
  surfaceContainerLow: "#0f1117",
  surfaceContainer: "#151821",
  surfaceContainerHigh: "#1b1e28",
  surfaceContainerHighest: "#232736",
  onSurface: "#d1d5db",
  onSurfaceVariant: "#8b93a3",
  outline: "#4a5163",
  outlineVariant: "#2a2f3d",
  inverseSurface: "#3a4152",
  inverseOnSurface: "#f3f4f6",
  error: "#f7768e",
  onError: "#0f1117",
  errorContainer: "#4a2530",
  onErrorContainer: "#ffd9df",
};

export const ScreenColors = createContext<Palette>(PALETTES[0]!);
