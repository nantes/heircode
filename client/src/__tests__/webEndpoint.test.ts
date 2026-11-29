import { describe, expect, it } from "vitest";
import { socketEndpoint } from "../webEndpoint";

const page = (protocol: string, host: string, hostname = host) => ({ protocol, host, hostname });
describe("web socket transport boundary", () => {
  it("uses TLS and the exact hosted page origin", () => {
    expect(socketEndpoint(page("https:", "meow.example:8443", "meow.example"), true)).toBe("wss://meow.example:8443/ws");
  });
  it("supports a same-origin local adapter without a fixed port", () => {
    expect(socketEndpoint(page("http:", "127.0.0.1:41231", "127.0.0.1"), true)).toBe("ws://127.0.0.1:41231/ws");
  });
  it("preserves local Vite development", () => {
    expect(socketEndpoint(page("http:", "localhost:5173", "localhost"), false)).toBe("ws://localhost:3000/ws");
  });
  it("never silently connects a remote build to unauthenticated port 3000", () => {
    expect(() => socketEndpoint(page("https:", "meow.example"), false)).toThrow("same-origin");
  });
  it("refuses file-origin wrappers rather than inventing a backend", () => {
    expect(() => socketEndpoint(page("file:", ""), true)).toThrow("HTTP or HTTPS");
  });
  it("supports local IPv6 development", () => {
    expect(socketEndpoint(page("http:", "[::1]:5173", "[::1]"), false)).toBe("ws://[::1]:3000/ws");
  });
});
