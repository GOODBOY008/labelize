  // Only the hosted editor advertises a browser engine. The native server
  // may have custom fonts or a different feature set, so keep using its API.
  var browserPreview = null;
  function startBrowserPreview() {
    var config = document.querySelector('meta[name="labelize-preview-worker"]');
    if (!config || !window.Worker || !window.WebAssembly ||
        (navigator.connection && navigator.connection.saveData)) return;
    var worker;
    try {
      worker = new Worker(config.content, { type: "module" });
    } catch (_) { return; }

    // Allow one operation at a time. While rendering a complex label, keep
    // only the latest edit of each kind rather than building up a backlog.
    var queued = new Map();
    var active = null;
    var timer;
    function next() {
      if (active || !queued.size) return;
      active = queued.values().next().value;
      queued.delete(active.kind);
      timer = setTimeout(stop, 15000);
      try {
        worker.postMessage({ kind: active.kind, code: active.code, params: active.params });
      } catch (_) { stop(); }
    }
    function request(kind, code, params, fallback) {
      return new Promise(function (resolve) {
        var previous = queued.get(kind);
        if (previous) previous.resolve(null);
        queued.set(kind, { kind: kind, code: code, params: params, resolve: resolve, fallback: fallback });
        next();
      });
    }
    function stop() {
      clearTimeout(timer);
      browserPreview = null;
      worker.terminate();
      // Only a current request should be retried over HTTP.
      if (active && queued.has(active.kind)) active.resolve(null);
      else if (active) queued.set(active.kind, active);
      active = null;
      queued.forEach(function (job) { job.resolve(job.fallback()); });
      queued.clear();
    }
    worker.onerror = worker.onmessageerror = stop;
    worker.onmessage = function (event) {
      var data = event.data;
      if (data.ready === false) return stop();
      if (data.ready === true) {
        browserPreview = request;
        return;
      }
      clearTimeout(timer);
      var type = data.status !== 200 ? "text/plain" :
        active.kind === "png" ? "image/png" : "application/json";
      active.resolve(new Response(data.body, { status: data.status, headers: { "Content-Type": type } }));
      active = null;
      next();
    };
  }

  // Start after routing, without delaying an initial render or loading the
  // engine for someone visiting just the documentation or API console.
  function warmPreview() {
    if (document.getElementById("playground-view").hidden) return;
    window.removeEventListener("hashchange", warmPreview);
    startBrowserPreview();
  }
