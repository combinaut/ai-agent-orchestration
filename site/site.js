(function () {
  var root = document.documentElement;
  var key = "mdbook-theme";
  function isLight(name) { return name === "light" || name === "rust"; }
  function apply(theme) { root.dataset.theme = theme; }
  var saved = null;
  try { saved = localStorage.getItem(key); } catch (e) {}
  apply(saved ? (isLight(saved) ? "light" : "dark") : matchMedia("(prefers-color-scheme: light)").matches ? "light" : "dark");

  document.addEventListener("DOMContentLoaded", function () {
  var toggle = document.getElementById("theme-toggle");
  if (toggle) {
    toggle.addEventListener("click", function () {
      var next = root.dataset.theme === "light" ? "dark" : "light";
      apply(next);
      try { localStorage.setItem(key, next === "light" ? "light" : "navy"); } catch (e) {}
    });
  }

  var diagram = document.querySelector(".diagram");
  if (diagram) { diagram.scrollLeft = (diagram.scrollWidth - diagram.clientWidth) / 2; }

  var dialog = document.getElementById("zoomed");
  if (dialog && dialog.showModal) {
    var large = dialog.querySelector("img");
    document.querySelectorAll("a.zoom").forEach(function (link) {
      link.addEventListener("click", function (event) {
        if (event.metaKey || event.ctrlKey || event.shiftKey) { return; }
        event.preventDefault();
        large.src = link.href;
        large.alt = link.querySelector("img").alt;
        dialog.showModal();
      });
    });
    dialog.addEventListener("click", function (event) {
      if (event.target === dialog || event.target === large) { dialog.close(); }
    });
  }

  document.querySelectorAll("[data-copy]").forEach(function (button) {
    button.addEventListener("click", function () {
      var text = document.getElementById(button.dataset.copy).textContent.trim();
      var done = function () {
        button.textContent = "Copied";
        setTimeout(function () { button.textContent = "Copy"; }, 1600);
      };
      if (navigator.clipboard) { navigator.clipboard.writeText(text).then(done); }
    });
  });
  });
})();
