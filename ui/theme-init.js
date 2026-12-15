(() => {
  try {
    const saved = localStorage.getItem("rustpix_theme") || "system";
    const dark =
      saved === "dark" ||
      (saved === "system" && window.matchMedia("(prefers-color-scheme: dark)").matches);
    document.documentElement.setAttribute("data-theme", dark ? "dark" : "light");
  } catch (_) {}
})();
