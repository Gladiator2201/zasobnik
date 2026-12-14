(function () {
  "use strict";
  var STORAGE_KEY = "danusia_imagine_prompts_v1"; // ten sam klucz co na karcie od Marysi
  var FOLLOW_KEY = "zasobnik_follow_grok";
  var T = window.__TAURI__;
  var inApp = !!(T && T.core);
  function invoke(cmd, args) { return inApp ? T.core.invoke(cmd, args || {}) : Promise.resolve(null); }
  if (!inApp) document.body.classList.add("browser");
  var S = window.ZSearch;
  var $ = function (id) { return document.getElementById(id); };

  var DEFAULT_PROMPTS = [
    { id: "bulhak-sepia-cala", title: "Styl Jana Bułhaka — sepia, cała postać, światłocień",
      text: "Pictorialist fine art photograph in the style of Jan Bułhak, 1920s Polish \"native photography\", full-length shot, entire figure visible from head to bare feet, wide framing with space around her, a young adult Scandinavian woman with very pale natural flaxen ash-blonde hair, almost white but not white, loosely falling over bare shoulders, wearing only a thin sheer linen shift slipping off her shoulders, tastefully implied nude, sensual yet modest, graceful standing pose, barefoot in tall meadow grasses among birches at the edge of a Polish village, fields fading into mist behind her, low golden sun behind her creating strong backlight and glowing rim light on her hair and silhouette, deep soft shadows, dramatic chiaroscuro, light filtering through the fabric, soft-focus lens, bromoil print texture, warm sepia tones, delicate grain, poetic dreamy atmosphere, serene expression, highly detailed, 8K" },
    { id: "bulhak-kolor-cala", title: "Styl Jana Bułhaka — w kolorze, cała postać, światłocień",
      text: "Fine art photograph inspired by Jan Bułhak's pictorialist style, softly muted natural colors like an early autochrome, full-length shot, entire figure visible from head to bare feet, wide framing with space around her, a young adult Scandinavian woman with very pale natural flaxen ash-blonde hair, pale champagne tone, almost white but not white, loosely falling over bare shoulders, wearing only a thin sheer linen shift slipping off her shoulders, tastefully implied nude, sensual yet modest, graceful standing pose, barefoot in tall meadow grasses among birches at the edge of a Polish village, misty fields behind her, low sun behind her creating strong backlight and glowing rim light on her hair and silhouette, deep soft shadows, dramatic chiaroscuro, light filtering through the fabric, soft-focus lens, delicate film grain, dreamy nostalgic mood, highly detailed, 8K" }
  ];

  function loadPrompts() {
    try {
      var raw = localStorage.getItem(STORAGE_KEY);
      if (!raw) { localStorage.setItem(STORAGE_KEY, JSON.stringify(DEFAULT_PROMPTS)); return DEFAULT_PROMPTS.slice(); }
      var parsed = JSON.parse(raw);
      return Array.isArray(parsed) ? parsed : DEFAULT_PROMPTS.slice();
    } catch (e) { return DEFAULT_PROMPTS.slice(); }
  }
  function savePrompts(list) { try { localStorage.setItem(STORAGE_KEY, JSON.stringify(list)); } catch (e) {} }
  var prompts = loadPrompts();
  var expandedIds = {};

  /* ---------- kopiowanie ---------- */
  function copyText(text, btn) {
    if (navigator.clipboard && navigator.clipboard.writeText) {
      navigator.clipboard.writeText(text).then(function () { showCopied(btn); }).catch(function () { fallbackCopy(text, btn); });
    } else fallbackCopy(text, btn);
  }
  function fallbackCopy(text, btn) {
    var ta = document.createElement("textarea"); ta.value = text; document.body.appendChild(ta); ta.select();
    try { document.execCommand("copy"); } catch (e) {}
    document.body.removeChild(ta); showCopied(btn);
  }
  function showCopied(btn) {
    var orig = btn.textContent; btn.textContent = "Skopiowano!"; btn.classList.add("copied");
    setTimeout(function () { btn.textContent = orig; btn.classList.remove("copied"); }, 1800);
  }

  /* ---------- lista + wyszukiwanie ---------- */
  var listEl = $("promptList"), searchEl = $("searchInput");
  function render() {
    var q = searchEl.value || "";
    var ts = S.terms(q);
    var filtered = prompts.filter(function (p) { return S.matches(p, ts); });
    $("count").textContent = ts.length ? ("Znaleziono " + filtered.length + " z " + prompts.length) : ("W zasobniku: " + prompts.length);
    listEl.innerHTML = "";
    if (filtered.length === 0) {
      var empty = document.createElement("p"); empty.className = "empty";
      empty.textContent = prompts.length === 0
        ? "Zasobnik jest pusty. Wklej pierwszy prompt w „Dodaj nowy prompt” i kliknij „Zapisz prompt”."
        : "Nie znaleziono promptu pasującego do wyszukiwania.";
      listEl.appendChild(empty); return;
    }
    filtered.forEach(function (item) {
      var card = document.createElement("div"); card.className = "prompt-item";
      var title = document.createElement("div"); title.className = "prompt-title"; title.innerHTML = S.highlight(item.title, ts);
      var body = document.createElement("pre"); body.className = "prompt-body"; body.innerHTML = S.highlight(item.text, ts);
      var long = item.text.length > 260 || item.text.split("\n").length > 5;
      var open = !!ts.length || expandedIds[item.id];
      if (long && !open) body.classList.add("clamp");
      var actions = document.createElement("div"); actions.className = "btn-row";
      var copyBtn = document.createElement("button"); copyBtn.type = "button"; copyBtn.className = "btn-copy"; copyBtn.textContent = "Kopiuj prompt";
      copyBtn.addEventListener("click", function () { copyText(item.text, copyBtn); });
      var delBtn = document.createElement("button"); delBtn.type = "button"; delBtn.className = "btn-danger"; delBtn.textContent = "Usuń";
      delBtn.addEventListener("click", function () {
        if (confirm("Na pewno usunąć prompt „" + item.title + "”?")) {
          prompts = prompts.filter(function (p) { return p.id !== item.id; }); savePrompts(prompts); render();
        }
      });
      actions.appendChild(copyBtn); actions.appendChild(delBtn);
      if (long && !ts.length) {
        var more = document.createElement("button"); more.type = "button"; more.className = "more";
        more.textContent = open ? "zwiń treść" : "pokaż całą treść";
        more.addEventListener("click", function () { expandedIds[item.id] = !open; render(); });
        actions.appendChild(more);
      }
      card.appendChild(title); card.appendChild(body); card.appendChild(actions); listEl.appendChild(card);
    });
  }
  searchEl.addEventListener("input", render);
  searchEl.addEventListener("keydown", function (e) { if (e.key === "Escape") { searchEl.value = ""; render(); } });

  /* ---------- dodawanie ---------- */
  $("saveBtn").addEventListener("click", function () {
    var titleEl = $("promptTitle"), textEl = $("promptText"), st = $("saveStatus");
    var title = titleEl.value.trim() || "Prompt bez nazwy";
    var text = textEl.value.trim();
    if (!text) { st.textContent = "Najpierw wklej treść promptu."; return; }
    prompts.unshift({ id: "p_" + Date.now(), title: title, text: text });
    savePrompts(prompts); titleEl.value = ""; textEl.value = "";
    st.textContent = "Zapisano w zasobniku!"; setTimeout(function () { st.textContent = ""; }, 2500);
    render();
  });

  /* ---------- kopia zapasowa ---------- */
  function io(msg) { $("ioStatus").textContent = msg; }
  $("exportBtn").addEventListener("click", function () {
    var d = new Date(), pad = function (n) { return (n < 10 ? "0" : "") + n; };
    var name = "Zasobnik-prompty-" + d.getFullYear() + "-" + pad(d.getMonth() + 1) + "-" + pad(d.getDate()) + "_" + pad(d.getHours()) + pad(d.getMinutes()) + ".json";
    var json = JSON.stringify({ app: "zasobnik", version: 1, exported: d.toISOString(), prompts: prompts }, null, 2);
    if (inApp) {
      invoke("export_json", { name: name, contents: json })
        .then(function (path) { io("Zapisano na Pulpicie: " + path); })
        .catch(function (e) { io("Nie udało się zapisać: " + e); });
    } else {
      var a = document.createElement("a");
      a.href = URL.createObjectURL(new Blob([json], { type: "application/json" })); a.download = name;
      document.body.appendChild(a); a.click(); a.remove();
      io("Plik " + name + " jest w Pobranych.");
    }
  });
  $("importBtn").addEventListener("click", function () { $("importFile").value = ""; $("importFile").click(); });
  $("importFile").addEventListener("change", function () {
    var f = this.files && this.files[0]; if (!f) return;
    var r = new FileReader();
    r.onload = function () {
      try {
        var res = S.mergePrompts(prompts, S.parseImport(String(r.result)));
        prompts = res.list; savePrompts(prompts); render();
        io("Wczytano: dodano " + res.added + ", pominięto (już były) " + res.skipped + ".");
      } catch (e) { io("Nie udało się wczytać: " + (e.message || e)); }
    };
    r.readAsText(f, "utf-8");
  });

  /* ---------- widzet: zwijanie, zwitek, ustawienia ---------- */
  var lastExpand = 0, settings = { autostart: false, follow_grok: true };
  window.zSetMode = function (m) {
    document.body.classList.toggle("mode-pill", m === "pill");
    if (m !== "pill") lastExpand = Date.now();
  };
  function collapse() { if (!inApp) return; window.zSetMode("pill"); invoke("collapse"); }
  function expand() { window.zSetMode("expanded"); invoke("expand"); }
  // jeden klik w zwitek = otworz
  // zwitek: zwykly klik = otworz panel; przeciagniecie (ruch >= ~5 px) = przesun zwitek, bez otwierania
  (function () {
    var pill = $("pill"), down = false, dragged = false, sx = 0, sy = 0;
    if (!inApp) { pill.addEventListener("click", expand); return; }
    pill.addEventListener("pointerdown", function (e) {
      if (e.button !== 0) return;
      down = true; dragged = false; sx = e.screenX; sy = e.screenY;
      try { pill.setPointerCapture(e.pointerId); } catch (x) {}
      invoke("pill_press");
      e.preventDefault();
    });
    pill.addEventListener("pointermove", function (e) {
      if (!down) return;
      if (Math.abs(e.screenX - sx) >= 3 || Math.abs(e.screenY - sy) >= 3) invoke("pill_drag");
    });
    function finish(e, cancelled) {
      if (!down) return;
      down = false;
      try { pill.releasePointerCapture(e.pointerId); } catch (x) {}
      invoke("pill_release").then(function (wasDrag) {
        dragged = !!wasDrag;
        if (!wasDrag && !cancelled) expand();
      });
    }
    pill.addEventListener("pointerup", function (e) { finish(e, false); });
    pill.addEventListener("pointercancel", function (e) { finish(e, true); });
    pill.addEventListener("click", function (e) { e.preventDefault(); });
    pill.addEventListener("dragstart", function (e) { e.preventDefault(); });
  })();
  // dwa kliki w pasek albo tlo (nie w pola tekstowe i przyciski) = zwin do rogu
  document.addEventListener("dblclick", function (e) {
    if (!inApp || document.body.classList.contains("mode-pill")) return;
    if (Date.now() - lastExpand < 700) return;
    if (e.target.closest("input,textarea,button,select,pre,summary,label,a,.prompt-title,.steps,.tip")) return;
    var sel = window.getSelection && window.getSelection(); if (sel) sel.removeAllRanges();
    collapse();
  });
  $("btnPill").addEventListener("click", collapse);
  $("btnClose").addEventListener("click", function () {
    if (settings.autostart) invoke("hide");
    else if (confirm("Zamknąć zasobnik? Prompty zostają zapisane.")) invoke("quit");
  });
  $("quitBtn").addEventListener("click", function () {
    if (confirm("Zakończyć program? Prompty zostają zapisane." + (settings.autostart ? " Wróci przy następnym starcie Windows." : ""))) invoke("quit");
  });

  function applySettings(s) {
    if (!s) return; settings = s;
    $("optAuto").checked = !!s.autostart; $("optFollow").checked = !!s.follow_grok;
    $("grokDot").classList.toggle("on", !!s.grok_seen);
    $("grokTxt").textContent = s.grok_seen ? "Grok jest otwarty — zasobnik czuwa." : "Nie widzę okna Groka.";
    $("btnClose").title = s.autostart ? "Schowaj do zasobnika przy zegarze" : "Zamknij zasobnik";
  }
  if (inApp) {
    var follow = localStorage.getItem(FOLLOW_KEY) !== "0";
    invoke("set_follow_grok", { on: follow }).then(function () { return invoke("get_settings"); }).then(applySettings);
    invoke("get_mode").then(function (m) { if (m) window.zSetMode(m); });
    setInterval(function () { invoke("get_settings").then(applySettings); }, 3000);
    $("optAuto").addEventListener("change", function () {
      invoke("set_autostart", { on: this.checked }).then(function () { return invoke("get_settings"); }).then(applySettings);
    });
    $("optFollow").addEventListener("change", function () {
      localStorage.setItem(FOLLOW_KEY, this.checked ? "1" : "0");
      invoke("set_follow_grok", { on: this.checked }).then(function () { return invoke("get_settings"); }).then(applySettings);
    });
    document.addEventListener("contextmenu", function (e) { if (!e.target.closest("input,textarea,pre")) e.preventDefault(); });
  }
  render();
})();
