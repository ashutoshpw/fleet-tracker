import { config } from "./config";
import { matchOperation, validateResponse } from "./spec";
import { coverage } from "./coverage";

export interface ApiResponse {
  status: number;
  headers: Headers;
  text: string;
  /** Parsed JSON body, or undefined when the body isn't JSON. */
  json: unknown;
  /** Problems found when checking the body against the OpenAPI schema. */
  schemaErrors: string[];
}

export interface RequestOptions {
  query?: Record<string, string | number | boolean | (string | number)[]>;
  json?: unknown;
  form?: Record<string, string>;
  headers?: Record<string, string>;
  /** Send no session cookie, to test what anonymous callers get. */
  anonymous?: boolean;
}

/** A Traccar API client that keeps its cookies and checks every response against the spec. */
export class Client {
  /** Cookies the server has set, by name. */
  readonly cookies = new Map<string, string>();

  /** The Cookie header this client sends, or undefined before the server has set any. */
  get cookie(): string | undefined {
    if (this.cookies.size === 0) return undefined;
    return [...this.cookies].map(([name, value]) => `${name}=${value}`).join("; ");
  }

  /** Stores each Set-Cookie of a response; an expired or emptied cookie is dropped. */
  private keepCookies(headers: Headers) {
    for (const header of headers.getSetCookie()) {
      const [pair = "", ...attributes] = header.split(";");
      const eq = pair.indexOf("=");
      if (eq <= 0) continue;
      const name = pair.slice(0, eq).trim();
      const value = pair.slice(eq + 1).trim();
      const expired = attributes.some((a) => {
        const [key = "", val = ""] = a.split("=").map((x) => x.trim());
        if (key.toLowerCase() === "max-age") return Number(val) <= 0;
        if (key.toLowerCase() === "expires") return Date.parse(val) <= Date.now();
        return false;
      });
      if (expired || value === "") this.cookies.delete(name);
      else this.cookies.set(name, value);
    }
  }

  constructor(readonly baseUrl: string = config.apiUrl) {}

  url(apiPath: string, query?: RequestOptions["query"]): string {
    const url = new URL(`${this.baseUrl}/api${apiPath}`);
    for (const [key, value] of Object.entries(query ?? {})) {
      for (const v of Array.isArray(value) ? value : [value]) url.searchParams.append(key, String(v));
    }
    return url.toString();
  }

  async request(method: string, apiPath: string, options: RequestOptions = {}): Promise<ApiResponse> {
    const headers: Record<string, string> = { Accept: "application/json", ...options.headers };
    let body: string | undefined;
    if (options.json !== undefined) {
      headers["Content-Type"] = "application/json";
      body = JSON.stringify(options.json);
    } else if (options.form) {
      headers["Content-Type"] = "application/x-www-form-urlencoded";
      body = new URLSearchParams(options.form).toString();
    }
    if (this.cookie && !options.anonymous) headers.Cookie = this.cookie;

    const res = await fetch(this.url(apiPath, options.query), { method, headers, body, redirect: "manual" });
    if (!options.anonymous) this.keepCookies(res.headers);

    const text = await res.text();
    let json: unknown;
    if (text && (res.headers.get("content-type") ?? "").includes("json")) {
      try {
        json = JSON.parse(text);
      } catch {
        json = undefined;
      }
    }

    const op = matchOperation(method, apiPath);
    const schemaErrors = op ? validateResponse(op, res.status, json) : [`no spec operation for ${method} ${apiPath}`];
    coverage.record(op, method, apiPath, res.status);
    return { status: res.status, headers: res.headers, text, json, schemaErrors };
  }

  get(path: string, options?: RequestOptions) {
    return this.request("GET", path, options);
  }
  post(path: string, options?: RequestOptions) {
    return this.request("POST", path, options);
  }
  put(path: string, options?: RequestOptions) {
    return this.request("PUT", path, options);
  }
  delete(path: string, options?: RequestOptions) {
    return this.request("DELETE", path, options);
  }
}
