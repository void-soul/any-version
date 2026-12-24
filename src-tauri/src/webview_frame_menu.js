// 注入到「不是本应用页面」的网页里：服务预览 iframe、服务独立窗口。
// 这些页面跨域，应用内的右键菜单组件够不着，因此在页面内自绘一个最小菜单，
// 替换 WebView2 自带菜单。页面自己处理了右键（preventDefault）时不介入。
(function () {
  "use strict";
  var framed = window.top !== window;
  // 主窗口顶层就是应用自身，由应用内的右键菜单负责
  if (!framed && !window.__kiraExternalWindow) return;

  var zh = /^zh/i.test(navigator.language || "");
  var host = null;

  function close() {
    if (host) host.remove();
    host = null;
  }

  function editableOf(target) {
    if (!target || !target.closest) return null;
    var el = target.closest("input, textarea, [contenteditable=''], [contenteditable='true']");
    return el && !el.disabled && !el.readOnly ? el : null;
  }

  function hasSelection(field) {
    if (field && typeof field.selectionStart === "number") {
      return field.selectionStart !== field.selectionEnd;
    }
    return String(window.getSelection() || "") !== "";
  }

  function entries(target) {
    var field = editableOf(target);
    var secret = !!field && field.type === "password";
    var selected = hasSelection(field) && !secret;
    var list = [];
    if (field) {
      list.push([zh ? "剪切" : "Cut", selected, function () { document.execCommand("cut"); }]);
    }
    list.push([zh ? "复制" : "Copy", selected, function () { document.execCommand("copy"); }]);
    if (field) {
      // 跨域页面读不到剪贴板，只能提示用快捷键
      list.push([zh ? "粘贴（请按 Ctrl+V）" : "Paste (press Ctrl+V)", false, null]);
    }
    list.push([zh ? "全选" : "Select all", true, function () { document.execCommand("selectAll"); }]);
    list.push(null);
    list.push([zh ? "后退" : "Back", true, function () { history.back(); }]);
    list.push([zh ? "前进" : "Forward", true, function () { history.forward(); }]);
    list.push([zh ? "刷新页面" : "Reload page", true, function () { location.reload(); }]);
    list.push(null);
    list.push(
      framed
        ? [zh ? "开发者工具" : "Developer tools", true, function () {
            window.parent.postMessage({ type: "kira:open-devtools" }, "*");
          }]
        : [zh ? "开发者工具（请按 F12）" : "Developer tools (press F12)", false, null]
    );
    return list;
  }

  function open(event) {
    close();
    host = document.createElement("div");
    var root = host.attachShadow({ mode: "closed" });
    var menu = document.createElement("div");
    menu.style.cssText =
      "position:fixed;z-index:2147483647;min-width:168px;padding:4px;border-radius:8px;" +
      "border:1px solid rgba(255,255,255,.14);background:#161b26;color:#e2e8f0;" +
      "box-shadow:0 12px 32px rgba(0,0,0,.5);font:12px/1.4 system-ui,sans-serif;user-select:none";
    // 不让菜单抢走焦点，否则输入框里的选区会丢
    menu.addEventListener("mousedown", function (e) { e.preventDefault(); });
    entries(event.target).forEach(function (entry) {
      var row = document.createElement("div");
      if (!entry) {
        row.style.cssText = "height:1px;margin:4px 0;background:rgba(255,255,255,.1)";
        menu.appendChild(row);
        return;
      }
      row.textContent = entry[0];
      row.style.cssText =
        "padding:5px 10px;border-radius:5px;cursor:default;opacity:" + (entry[1] ? "1" : ".45");
      if (entry[1]) {
        row.addEventListener("mouseenter", function () { row.style.background = "rgba(255,255,255,.1)"; });
        row.addEventListener("mouseleave", function () { row.style.background = ""; });
        row.addEventListener("click", function () { close(); entry[2](); });
      }
      menu.appendChild(row);
    });
    root.appendChild(menu);
    document.documentElement.appendChild(host);
    var box = menu.getBoundingClientRect();
    menu.style.left = Math.max(4, Math.min(event.clientX, innerWidth - box.width - 4)) + "px";
    menu.style.top = Math.max(4, Math.min(event.clientY, innerHeight - box.height - 4)) + "px";
  }

  window.addEventListener("contextmenu", function (event) {
    if (event.defaultPrevented) return;
    event.preventDefault();
    open(event);
  });
  window.addEventListener("mousedown", function (event) {
    if (host && event.target !== host) close();
  }, true);
  window.addEventListener("keydown", function (event) {
    if (event.key === "Escape") close();
  }, true);
  window.addEventListener("blur", close);
})();
