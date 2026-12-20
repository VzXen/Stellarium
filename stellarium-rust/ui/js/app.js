// The Rust application owns navigation, controls and device state. Offer a
// recovery path even if the browser fails to fetch or initialize the WASM.
(() => {
  const root = document.documentElement;
  const startup = document.querySelector(".startup");
  const retry = startup.querySelector("a");
  retry.href = location.href;
  const timer = setTimeout(() => {
    if (root.classList.contains("rust-ready")) return;
    startup.querySelector("span").textContent = "Stellarium is taking longer than usual to load. Check your connection or retry.";
    retry.hidden = false;
  }, 12000);
  const ready = () => {
    if (!root.classList.contains("rust-ready")) return;
    clearTimeout(timer);
    observer.disconnect();
    for (const screen of document.querySelectorAll("[data-screen]")) {
      screen.dataset.aiId ||= screen.dataset.screen;
    }
  };
  const observer = new MutationObserver(ready);
  observer.observe(root, { attributes: true, attributeFilter: ["class"] });
  ready();
})();
