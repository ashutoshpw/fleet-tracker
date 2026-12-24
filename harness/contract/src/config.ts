/** Settings for one contract run, read from the environment. */
export interface ContractConfig {
  /** Base URL of the server under test, without /api, e.g. http://127.0.0.1:8082. */
  apiUrl: string;
  /** OsmAnd endpoint used to feed positions, e.g. http://127.0.0.1:5055. */
  osmandUrl: string;
  /** Existing admin login. When unset, the run creates the first user on an empty server. */
  email?: string;
  password?: string;
  /** Free label for reports: "traccar" or "fleet". */
  target: string;
  /** When true, write shape snapshots instead of comparing against them. */
  updateSnapshots: boolean;
}

function trimSlash(url: string): string {
  return url.replace(/\/+$/, "");
}

export function loadConfig(env: Record<string, string | undefined> = process.env): ContractConfig {
  return {
    apiUrl: trimSlash(env.CONTRACT_API_URL ?? "http://127.0.0.1:8082"),
    osmandUrl: trimSlash(env.CONTRACT_OSMAND_URL ?? "http://127.0.0.1:5055"),
    email: env.CONTRACT_EMAIL || undefined,
    password: env.CONTRACT_PASSWORD || undefined,
    target: env.CONTRACT_TARGET ?? "traccar",
    updateSnapshots: env.CONTRACT_UPDATE_SNAPSHOTS === "1",
  };
}

export const config = loadConfig();

/** A prefix that keeps names from different runs on one server apart. */
export const runId = `ct${Date.now().toString(36)}`;
