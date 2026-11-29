export interface PageOrigin {
  protocol: string;
  host: string;
  hostname: string;
}

/** Hosted and packaged builds use the page origin, including TLS and port. */
export function socketEndpoint(page: PageOrigin, sameOrigin: boolean): string {
  if (page.protocol !== "http:" && page.protocol !== "https:") {
    throw new Error("Meow needs an HTTP or HTTPS origin");
  }
  if (sameOrigin) {
    return `${page.protocol === "https:" ? "wss:" : "ws:"}//${page.host}/ws`;
  }
  const local = page.hostname === "127.0.0.1" || page.hostname === "localhost" || page.hostname === "[::1]";
  if (!local) {
    throw new Error("Remote Meow requires a same-origin web build");
  }
  return `${page.protocol === "https:" ? "wss:" : "ws:"}//${page.hostname}:3000/ws`;
}
