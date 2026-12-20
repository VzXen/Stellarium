// Scale the casing and its live viewport together. Resizing the iframe keeps
// the same running WebAssembly instance, including the active screen and edits.
const canvas = document.querySelector("#canvas");
const handset = document.querySelector("#handset");
const slot = document.querySelector("#slot");
const frame = document.querySelector("iframe");
const size = document.querySelector("#size");
const rotate = document.querySelector("#rotate");
const zoom = document.querySelector("#zoom");
const clock = document.querySelector("time");
const glass = document.querySelector(".glass");
let landscape = false;
let actual = false;

function fit() {
  const [width, height] = size.value.split("x").map(Number);
  frame.width = landscape ? height : width;
  frame.height = landscape ? width : height;
  handset.classList.toggle("landscape", landscape);
  canvas.classList.toggle("actual", actual);
  const padding = getComputedStyle(canvas);
  const availableWidth = canvas.clientWidth - parseFloat(padding.paddingLeft) - parseFloat(padding.paddingRight);
  const availableHeight = canvas.clientHeight - parseFloat(padding.paddingTop) - parseFloat(padding.paddingBottom);
  const scale = actual ? 1 : Math.max(0, Math.min(1, availableWidth / handset.offsetWidth, availableHeight / handset.offsetHeight));
  slot.style.width = `${handset.offsetWidth * scale}px`;
  slot.style.height = `${handset.offsetHeight * scale}px`;
  handset.style.transform = `scale(${scale})`;
  zoom.textContent = actual ? "Fit" : "100%";
  zoom.title = actual ? "Fit phone to window" : "Show at actual size";
  zoom.setAttribute("aria-label", zoom.title);
}
size.addEventListener("change", fit);
rotate.addEventListener("click", () => {
  landscape = !landscape;
  rotate.setAttribute("aria-pressed", String(landscape));
  fit();
});
zoom.addEventListener("click", () => {
  actual = !actual;
  fit();
});
new ResizeObserver(fit).observe(canvas);
fit();

function time() {
  clock.textContent = new Date().toTimeString().slice(0, 5);
}
time();
setInterval(time, 10000);

function matchTheme() {
  const device = frame.contentDocument?.querySelector("#device");
  if (!device) return;
  const sync = () => {
    const style = getComputedStyle(device);
    glass.style.background = style.getPropertyValue("--bg");
    glass.style.color = style.getPropertyValue("--text");
  };
  new MutationObserver(sync).observe(device, { attributes: true, attributeFilter: ["data-theme", "style"] });
  sync();
}
if (frame.contentDocument?.querySelector("#device")) matchTheme();
else frame.addEventListener("load", matchTheme);
