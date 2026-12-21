// The appearance: light, dark, or the same as macOS. The styles only know
// `data-theme`, so all three choices go through this file.

const dark = matchMedia("(prefers-color-scheme: dark)");
let choice = "system";

export function useAppearance(name = choice) {
  choice = name;
  document.documentElement.dataset.theme = name === "system" ? (dark.matches ? "dark" : "light") : name;
}

dark.addEventListener("change", () => useAppearance());
useAppearance();
