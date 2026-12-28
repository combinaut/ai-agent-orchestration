(function () {
  var root = document.documentElement;
  var key = "mdbook-theme";
  try {
    var saved = localStorage.getItem(key);
    if (saved === "light" || saved === "rust") root.dataset.theme = "light";
  } catch (e) {}

  document.addEventListener("DOMContentLoaded", function () {
  var theme = document.getElementById("theme");
  function label() { theme.textContent = root.dataset.theme === "light" ? "Dark" : "Light"; }
  label();
  theme.hidden = false;
  theme.addEventListener("click", function () {
    var light = root.dataset.theme !== "light";
    root.dataset.theme = light ? "light" : "dark";
    label();
    try { localStorage.setItem(key, light ? "light" : "navy"); } catch (e) {}
  });

  document.querySelectorAll("[data-copy]").forEach(function (b) {
    if (!navigator.clipboard) return;
    b.hidden = false;
    b.addEventListener("click", function () {
      navigator.clipboard.writeText(document.getElementById(b.dataset.copy).textContent.trim()).then(function () {
        b.textContent = "Copied";
        setTimeout(function () { b.textContent = "Copy"; }, 1600);
      });
    });
  });

  if (matchMedia("(prefers-reduced-motion: reduce)").matches) return;

  var typed = document.getElementById("typed");
  var goal = typed.textContent;
  var rows = Array.prototype.slice.call(document.querySelectorAll("#scene .new"));
  var fix = rows[1], timer, paused = false, step = 0;
  var button = document.getElementById("motion");

  function status(row, name) {
    row.classList.remove("work", "done");
    row.classList.add(name);
  }
  rows.forEach(function (r) { r.classList.add("js-wait"); });
  var group = rows[0].parentNode;
  group.style.borderColor = "transparent";
  status(fix, "work");
  typed.textContent = "";

  // Steps 1 to goal.length type the goal; the rest reveal the sidebar rows.
  function next() {
    step += 1;
    var after = step - goal.length, wait = 38;
    if (after <= 0) {
      typed.textContent = goal.slice(0, step);
      if (after === 0) wait = 900;
    } else if (after === 1) { rows[0].classList.remove("js-wait"); group.style.borderColor = ""; wait = 1000; }
    else if (after === 2) { fix.classList.remove("js-wait"); wait = 2600; }
    else if (after === 3) { status(fix, "done"); wait = 700; }
    else { rows[2].classList.remove("js-wait"); return; }
    timer = setTimeout(next, wait);
  }
  timer = setTimeout(next, 700);

  button.hidden = false;
  button.addEventListener("click", function () {
    paused = !paused;
    document.body.classList.toggle("paused", paused);
    button.textContent = paused ? "Play motion" : "Pause motion";
    clearTimeout(timer);
    if (!paused && step < goal.length + 4) next();
  });
  });
})();
