// Maps pipeline handler classes (decoders, frame decoders, encoders) to
// Traccar protocol names, by reading which handlers each *Protocol class
// adds to its pipelines. Handlers only used inside other handlers (e.g.
// Gl200TextProtocolDecoder inside Gl200ProtocolDecoder) or only extended by
// them are resolved through those classes.

import { readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { tokenize } from "./lexer";

export interface ProtocolMap {
  /** protocol name -> Protocol class */
  protocols: Map<string, string>;
  /** Resolve a handler class to protocol names (sorted, best match first). */
  protocolsFor(cls: string): string[];
}

/** BaseProtocol.nameFromClass: drop the "Protocol" suffix, lower-case (Locale.ROOT). */
export function nameFromClass(cls: string): string {
  return cls.slice(0, cls.length - 8).toLowerCase();
}

export function loadProtocolMap(protocolDir: string): ProtocolMap {
  const uses = new Map<string, Set<string>>(); // class -> classes it instantiates
  const supers = new Map<string, string>(); // class -> superclass
  const protocols = new Map<string, string>();
  for (const f of readdirSync(protocolDir).filter((x) => x.endsWith(".java")).sort()) {
    const cls = f.slice(0, -5);
    const toks = tokenize(readFileSync(join(protocolDir, f), "utf8"));
    const used = new Set<string>();
    for (let i = 0; i < toks.length - 1; i++) {
      if (toks[i].kind === "keyword" && toks[i].text === "new" && toks[i + 1].kind === "ident") used.add(toks[i + 1].text);
      if (toks[i].kind === "keyword" && toks[i].text === "class" && toks[i + 1].text === cls) {
        // class Cls [<...>] extends Super
        for (let j = i + 2; j < Math.min(i + 12, toks.length - 1); j++) {
          if (toks[j].text === "extends" && toks[j + 1].kind === "ident") { supers.set(cls, toks[j + 1].text); break; }
          if (toks[j].text === "{") break;
        }
      }
    }
    uses.set(cls, used);
    if (supers.get(cls) === "BaseProtocol" && cls.endsWith("Protocol")) protocols.set(nameFromClass(cls), cls);
  }
  const protocolByClass = new Map<string, string>();
  for (const [name, cls] of protocols) protocolByClass.set(cls, name);

  // reverse edges: handler -> classes that instantiate or extend it
  const users = new Map<string, Set<string>>();
  const addEdge = (from: string, to: string) => {
    if (!users.has(from)) users.set(from, new Set());
    users.get(from)!.add(to);
  };
  for (const [cls, used] of uses) for (const u of used) if (u !== cls) addEdge(u, cls);
  for (const [cls, sup] of supers) addEdge(sup, cls);

  const cache = new Map<string, string[]>();
  const protocolsFor = (cls: string): string[] => {
    if (cache.has(cls)) return cache.get(cls)!;
    const found = new Set<string>();
    const seen = new Set<string>([cls]);
    let frontier = [cls];
    // breadth-first: stop at the first depth that reaches a protocol class
    while (frontier.length && found.size === 0) {
      const nextFrontier: string[] = [];
      for (const c of frontier) {
        for (const u of users.get(c) ?? []) {
          if (protocolByClass.has(u)) found.add(protocolByClass.get(u)!);
          else if (!seen.has(u)) { seen.add(u); nextFrontier.push(u); }
        }
      }
      frontier = nextFrontier;
    }
    const lower = cls.toLowerCase();
    const result = [...found].sort((a, b) => {
      // prefer the protocol whose name prefixes the class name, longest first
      const pa = lower.startsWith(a) ? a.length : -1;
      const pb = lower.startsWith(b) ? b.length : -1;
      if (pa !== pb) return pb - pa;
      return a < b ? -1 : a > b ? 1 : 0;
    });
    cache.set(cls, result);
    return result;
  };
  return { protocols, protocolsFor };
}
