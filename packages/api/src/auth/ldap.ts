// Ported from Traccar (https://github.com/traccar/traccar), Copyright 2017 - 2024 Anton Tananaev (anton@traccar.org),
// Copyright 2017 - 2018 Andrey Kunitsyn (andrey@traccar.org), Apache License 2.0. Modified: rewritten in TypeScript.
import { Client, type Entry } from 'ldapts';
import { type Config, Keys } from '../config/index';
import { errorText, type Logger } from '../logger';
import { create, User } from '../model/index';

const ESCAPES: Record<string, string> = {
  '\\': '\\5c', '*': '\\2a', '(': '\\28', ')': '\\29', '&': '\\26', '|': '\\7c', '=': '\\3d', '\0': '\\00',
};

export const escapeFilter = (value: string): string => value.replace(/[\\*()&|=\0]/g, (char) => ESCAPES[char]!);

function firstValue(entry: Entry, attribute: string): string | null {
  const key = Object.keys(entry).find((name) => name.toLowerCase() === attribute.toLowerCase());
  const value = key === undefined ? undefined : entry[key];
  const first = Array.isArray(value) ? value[0] : value;
  return first === undefined ? null : first.toString();
}

/** Checks passwords against a directory and reads names and roles from it. */
export class LdapProvider {
  private readonly searchFilter: string;
  private readonly adminFilter: string | null;

  constructor(private readonly url: string, private readonly config: Config, private readonly logger: Logger) {
    const id = config.string(Keys.LDAP_ID_ATTRIBUTE);
    this.searchFilter = config.string(Keys.LDAP_SEARCH_FILTER) ?? `(${id}=:login)`;
    const adminGroup = config.string(Keys.LDAP_ADMIN_GROUP);
    this.adminFilter = config.string(Keys.LDAP_ADMIN_FILTER)
      ?? (adminGroup ? `(&(${id}=:login)(memberOf=${adminGroup}))` : null);
  }

  private async withClient<T>(dn: string, password: string, fn: (client: Client) => Promise<T>): Promise<T> {
    const client = new Client({ url: this.url, connectTimeout: 5000, timeout: 10_000 });
    try {
      await client.bind(dn, password);
      return await fn(client);
    } finally {
      await client.unbind().catch(() => {});
    }
  }

  /** The single entry that matches, or null for none or several. */
  private async find(filter: string, login: string, attributes: string[]): Promise<Entry | null> {
    const { config } = this;
    return this.withClient(
      config.string(Keys.LDAP_USER) ?? '', config.string(Keys.LDAP_PASSWORD) ?? '', async (client) => {
        const { searchEntries } = await client.search(config.string(Keys.LDAP_BASE) ?? '', {
          scope: 'sub', filter: filter.replaceAll(':login', escapeFilter(login)), attributes, sizeLimit: 2,
        });
        if (searchEntries.length > 1) {
          this.logger.warn('LDAP search matched several users');
          return null;
        }
        return searchEntries[0] ?? null;
      },
    );
  }

  private get userAttributes(): string[] {
    return [Keys.LDAP_ID_ATTRIBUTE, Keys.LDAP_NAME_ATTRIBUTE, Keys.LDAP_MAIN_ATTRIBUTE]
      .map((key) => this.config.string(key));
  }

  async login(login: string, password: string | null): Promise<boolean> {
    // A bind with an empty password succeeds as anonymous, so it proves nothing.
    if (!password) return false;
    try {
      const entry = await this.find(this.searchFilter, login, this.userAttributes);
      if (!entry) return false;
      await this.withClient(entry.dn, password, async () => {});
      return true;
    } catch (error) {
      this.logger.info('LDAP sign-in failed', { error: errorText(error) });
      return false;
    }
  }

  async getUser(login: string): Promise<User> {
    const user = create(User);
    try {
      const entry = await this.find(this.searchFilter, login, this.userAttributes);
      if (entry) {
        const [id, name, mail] = this.userAttributes as [string, string, string];
        user.login = (firstValue(entry, id) ?? login).toLowerCase();
        user.name = firstValue(entry, name) ?? login;
        user.email = (firstValue(entry, mail) ?? login).trim().toLowerCase();
      }
      user.administrator = await this.isAdmin(login);
    } catch (error) {
      this.logger.warn('LDAP lookup failed', { error: errorText(error) });
      Object.assign(user, { login, name: login, email: login });
    }
    return user;
  }

  private async isAdmin(login: string): Promise<boolean> {
    if (!this.adminFilter) return false;
    try {
      return await this.find(this.adminFilter, login, ['dn']) !== null;
    } catch {
      return false;
    }
  }
}
