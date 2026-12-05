(function () {
  if (window.__nihilistPage) return;
  window.__nihilistPage = true;
  var reps = [];
  var origFetch = window.fetch ? window.fetch.bind(window) : null;
  if (origFetch) {
    window.fetch = function (input, init) {
      var url = typeof input === "string" ? input : (input && input.url) || "";
      for (var i = 0; i < reps.length; i++) {
        try {
          if (new RegExp(reps[i].match).test(url)) {
            return Promise.resolve(new Response(reps[i].body || "", {
              status: 200,
              headers: { "content-type": reps[i].type || "text/css" }
            }));
          }
        } catch (e) {}
      }
      return origFetch(input, init);
    };
  }
  var observer = null;
  function lockStyles() {
    document.querySelectorAll('link[rel~="stylesheet"]').forEach(function (node) {
      node.disabled = true;
    });
    document.querySelectorAll("style").forEach(function (node) {
      if (node.id !== "nihilist-style" && node.parentNode) node.parentNode.removeChild(node);
    });
  }
  function apply(preset) {
    if (!preset) return;
    if (!document.documentElement) {
      document.addEventListener("DOMContentLoaded", () => apply(preset), { once: true });
      return;
    }
    var style = document.getElementById("nihilist-style");
    if (!style) {
      style = document.createElement("style");
      style.id = "nihilist-style";
      (document.documentElement || document.head).appendChild(style);
    }
    style.textContent = preset.css || "";
    reps = preset.replacements || [];
    if (preset.replaceStyles) {
      lockStyles();
      if (!observer && document.documentElement) {
        observer = new MutationObserver(lockStyles);
        observer.observe(document.documentElement, { childList: true, subtree: true });
      }
    } else if (observer) {
      observer.disconnect();
      observer = null;
    }
  }
  document.addEventListener("nihilist-apply", function (event) {
    apply(event.detail);
  });
  document.addEventListener("nihilist-run", function (event) {
    const run = () => {
      try { (0, eval)(event.detail); } catch (e) {}
    };
    if (document.readyState === "loading") {
      document.addEventListener("DOMContentLoaded", run, { once: true });
    } else {
      run();
    }
  });
})();
