/* Wyszukiwanie jak w galerii albumow: na biezaco, bez wielkosci liter i bez polskich znakow (a = ą, l = ł ...). */
(function (root) {
  "use strict";
  var COMBINING = /[\u0300-\u036f]/g;
  function foldChar(ch) {
    var l = ch.toLowerCase();
    if (l === "ł") return "l";
    var n = l.normalize("NFD").replace(COMBINING, "");
    return n || l;
  }
  // zwraca tekst "zlozony" + mape: indeks w zlozonym -> [poczatek, koniec) w oryginale
  function foldMap(s) {
    s = String(s == null ? "" : s);
    var out = "", start = [], end = [], i = 0;
    for (var cp of s) {
      var f = foldChar(cp);
      for (var k = 0; k < f.length; k++) { start.push(i); end.push(i + cp.length); }
      out += f; i += cp.length;
    }
    return { text: out, start: start, end: end };
  }
  function fold(s) { return foldMap(s).text; }
  function terms(q) { return fold(q).split(/\s+/).filter(Boolean); }
  function matches(item, ts) {
    if (!ts.length) return true;
    var hay = fold((item.title || "") + "\n" + (item.text || ""));
    return ts.every(function (t) { return hay.indexOf(t) !== -1; });
  }
  function ranges(text, ts) {
    var m = foldMap(text), r = [];
    ts.forEach(function (t) {
      var from = 0, at;
      while (t && (at = m.text.indexOf(t, from)) !== -1) {
        r.push([m.start[at], m.end[at + t.length - 1]]);
        from = at + t.length;
      }
    });
    r.sort(function (a, b) { return a[0] - b[0]; });
    var merged = [];
    r.forEach(function (x) {
      var last = merged[merged.length - 1];
      if (last && x[0] <= last[1]) last[1] = Math.max(last[1], x[1]); else merged.push([x[0], x[1]]);
    });
    return merged;
  }
  function esc(s) {
    return String(s).replace(/[&<>"']/g, function (c) {
      return { "&": "&amp;", "<": "&lt;", ">": "&gt;", '"': "&quot;", "'": "&#39;" }[c];
    });
  }
  function highlight(text, ts) {
    text = String(text == null ? "" : text);
    var out = "", pos = 0;
    ranges(text, ts).forEach(function (r) {
      out += esc(text.slice(pos, r[0])) + "<mark>" + esc(text.slice(r[0], r[1])) + "</mark>";
      pos = r[1];
    });
    return out + esc(text.slice(pos));
  }
  function filter(list, q) {
    var ts = terms(q);
    return list.filter(function (p) { return matches(p, ts); });
  }
  // przyjmuje kopie z Zasobnika, czysta tablice z karty Marysi albo {prompts:[...]}
  function parseImport(raw) {
    var data = typeof raw === "string" ? JSON.parse(raw) : raw;
    var arr = Array.isArray(data) ? data : (data && Array.isArray(data.prompts) ? data.prompts : null);
    if (!arr) throw new Error("To nie jest plik z promptami.");
    return arr.map(function (p, i) {
      if (typeof p === "string") p = { text: p };
      var text = String(p.text || p.prompt || p.tresc || "").trim();
      var title = String(p.title || p.name || p.nazwa || "").trim() || "Prompt bez nazwy";
      return { id: String(p.id || ("imp_" + Date.now() + "_" + i)), title: title, text: text };
    }).filter(function (p) { return p.text; });
  }
  function mergePrompts(current, incoming) {
    var seenText = {}, seenId = {};
    current.forEach(function (p) { seenText[fold(p.text).replace(/\s+/g, " ").trim()] = 1; seenId[p.id] = 1; });
    var added = 0, skipped = 0, out = current.slice();
    incoming.forEach(function (p) {
      var key = fold(p.text).replace(/\s+/g, " ").trim();
      if (seenText[key]) { skipped++; return; }
      var q = { id: p.id, title: p.title, text: p.text };
      if (seenId[q.id]) q.id = q.id + "_" + Date.now() + "_" + added;
      seenText[key] = 1; seenId[q.id] = 1; out.push(q); added++;
    });
    return { list: out, added: added, skipped: skipped };
  }
  var api = { fold: fold, terms: terms, matches: matches, ranges: ranges, highlight: highlight, filter: filter, esc: esc, parseImport: parseImport, mergePrompts: mergePrompts };
  if (typeof module !== "undefined" && module.exports) module.exports = api;
  root.ZSearch = api;
})(typeof window !== "undefined" ? window : globalThis);
