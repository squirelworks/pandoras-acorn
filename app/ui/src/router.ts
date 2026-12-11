// Hash routes: "" library, install, disc/<id>, notices/<id>, licences/<id>, play/<id>/<lesson>, unit/<id>/<unit> (notes and readings), review/<id>[/practise or /unit~<unit id>].

export function go(route: string): void {
  const next = `#/${route}`;
  if (location.hash === next) window.dispatchEvent(new HashChangeEvent("hashchange"));
  else location.hash = next;
}

export function current(): string[] {
  return location.hash.replace(/^#\/?/, "").split("/").filter(Boolean).map(decodeURIComponent);
}
