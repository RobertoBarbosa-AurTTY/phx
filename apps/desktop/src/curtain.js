(reason) => {
  let box = document.getElementById("phx-focus");
  if (!reason) return box?.remove();
  if (!box) {
    if (document.fullscreenElement) void document.exitFullscreen();
    for (const f of document.querySelectorAll("iframe")) f.contentWindow?.postMessage('{"event":"command","func":"pauseVideo","args":[]}', "*");
    box = document.createElement("dialog");
    box.id = "phx-focus";
    box.style.cssText =
      "position:fixed;inset:0;width:100vw;height:100vh;max-width:none;max-height:none;margin:0;border:0;display:flex;align-items:center;justify-content:center;background:rgba(15,17,23,.6);backdrop-filter:blur(28px);color:#fff;font:600 1.25rem system-ui,sans-serif";
    // No key reaches the page while it is covered.
    for (const e of ["cancel", "keydown", "keyup"]) box.addEventListener(e, (k) => (k.preventDefault(), k.stopPropagation()));
    box.tabIndex = -1;
    document.body.append(box);
    box.showModal();
    box.focus();
  }
  box.textContent = `modo foco: ${reason}`;
}
