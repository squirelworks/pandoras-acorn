// Tiny DOM helpers; no framework.

type Child = Node | string | null | undefined | false;
type Attrs = Record<string, string | boolean | ((ev: Event) => void) | undefined>;

export function h<K extends keyof HTMLElementTagNameMap>(tag: K, attrs: Attrs = {}, ...children: Child[]): HTMLElementTagNameMap[K] {
  const el = document.createElement(tag);
  for (const [k, v] of Object.entries(attrs)) {
    if (v === undefined || v === false) continue;
    if (typeof v === "function") el.addEventListener(k.replace(/^on/, ""), v);
    else if (v === true) el.setAttribute(k, "");
    else el.setAttribute(k, v);
  }
  for (const c of children) {
    if (c === null || c === undefined || c === false) continue;
    el.append(typeof c === "string" ? document.createTextNode(c) : c);
  }
  return el;
}

export function mount(root: HTMLElement, ...nodes: Child[]): void {
  root.replaceChildren();
  for (const n of nodes) if (n) root.append(typeof n === "string" ? document.createTextNode(n) : n);
}

/** An inline yes/no question (confirm() is unreliable inside WebView hosts). */
export function ask(into: HTMLElement, message: string, yes: string, no: string, onYes: () => void | Promise<void>): void {
  into.replaceChildren(
    h(
      "div",
      { class: "confirm", role: "alertdialog" },
      h("p", {}, message),
      h("div", { class: "row" }, h("button", { class: "primary", onclick: () => void onYes() }, yes), h("button", { class: "link", onclick: () => into.replaceChildren() }, no)),
    ),
  );
}
