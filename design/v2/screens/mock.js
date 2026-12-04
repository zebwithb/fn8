// Mockup helper. Add "#light" to the address of a mockup to see the light theme.
// The real UI sets data-theme on the root element from the Theme setting.
function applyTheme() {
  document.documentElement.dataset.theme = location.hash === "#light" ? "light" : "dark";
}
applyTheme();
addEventListener("hashchange", applyTheme);
