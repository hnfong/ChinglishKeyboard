/**
 * Mirror-div caret coordinate measurement for both <textarea> and <input type="text">.
 */
const MIRROR_STYLE_PROPS = [
  "direction",
  "boxSizing",
  "width",
  "height",
  "overflowX",
  "overflowY",
  "borderTopWidth",
  "borderRightWidth",
  "borderBottomWidth",
  "borderLeftWidth",
  "borderStyle",
  "paddingTop",
  "paddingRight",
  "paddingBottom",
  "paddingLeft",
  "fontStyle",
  "fontVariant",
  "fontWeight",
  "fontStretch",
  "fontSize",
  "fontSizeAdjust",
  "lineHeight",
  "fontFamily",
  "textAlign",
  "textTransform",
  "textIndent",
  "textDecoration",
  "letterSpacing",
  "wordSpacing",
  "tabSize",
];

function getCaretRect(el) {
  const elRect = el.getBoundingClientRect();
  if (typeof window === "undefined" || typeof window.getComputedStyle !== "function") {
    return {
      left: elRect.left,
      top: elRect.top,
      bottom: elRect.bottom,
      height: elRect.height || 20,
    };
  }

  const isInput = el.tagName === "INPUT";
  const style = window.getComputedStyle(el);
  const mirror = document.createElement("div");

  mirror.style.position = "fixed";
  mirror.style.visibility = "hidden";
  mirror.style.pointerEvents = "none";
  mirror.style.top = "0px";
  mirror.style.left = "-9999px";

  for (const prop of MIRROR_STYLE_PROPS) {
    mirror.style[prop] = style[prop];
  }

  if (isInput) {
    mirror.style.whiteSpace = "pre";
    mirror.style.width = "auto";
    mirror.style.height = "auto";
  } else {
    mirror.style.whiteSpace = "pre-wrap";
    mirror.style.wordWrap = "break-word";
  }

  const pos = typeof el.selectionEnd === "number" ? el.selectionEnd : el.value.length;
  const textBefore = el.value.slice(0, pos);
  mirror.textContent = textBefore;

  const marker = document.createElement("span");
  marker.textContent = el.value.slice(pos) || "\u200b";
  mirror.appendChild(marker);

  document.body.appendChild(mirror);
  const lineH = parseFloat(style.lineHeight) || parseFloat(style.fontSize) * 1.3 || 20;
  const relLeft = marker.offsetLeft - (el.scrollLeft || 0);
  const relTop = isInput ? parseFloat(style.paddingTop) || 4 : marker.offsetTop - (el.scrollTop || 0);
  document.body.removeChild(mirror);

  const clampedLeft = Math.max(elRect.left, Math.min(elRect.right - 16, elRect.left + relLeft));
  const clampedTop = Math.max(elRect.top, Math.min(elRect.bottom - lineH, elRect.top + relTop));

  return {
    left: clampedLeft,
    top: clampedTop,
    bottom: clampedTop + lineH,
    height: lineH,
  };
}
