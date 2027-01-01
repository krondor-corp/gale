// Shared by every page: the dark-mode toggle. The theme is applied before
// paint by the inline snippet in each page's <head>.
const root = document.documentElement;
const button = document.getElementById("theme-toggle");

function label() {
  const dark = root.dataset.theme === "dark";
  button.textContent = dark ? "Light" : "Dark";
  button.title = dark ? "Switch to light mode" : "Switch to dark mode";
}

button.addEventListener("click", () => {
  root.dataset.theme = root.dataset.theme === "dark" ? "light" : "dark";
  localStorage.setItem("gale-theme", root.dataset.theme);
  label();
});
label();
