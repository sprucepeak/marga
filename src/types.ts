export type ProxyType = 'socks5' | 'http';

export interface ProxyConfig {
  protocol: ProxyType;
  host: string;
  port: number;
  username?: string | null;
  password?: string | null;
}

export type MatchType = 'exact' | 'prefix' | 'wildcard';

export interface AppRule {
  id: string;
  name: string;
  path: string;
  match_type: MatchType;
  include_children: boolean;
  enabled: boolean;
}

export type DomainMatchType = 'exact' | 'suffix' | 'keyword' | 'prefix';

export interface DomainRule {
  id: string;
  pattern: string;
  match_type: DomainMatchType;
  enabled: boolean;
}

export interface AppSettings {
  bypass_lan: boolean;
  block_udp_443: boolean;
  block_udp_53?: boolean;
  auto_start: boolean;
  minimize_to_tray: boolean;
}

export interface AppConfig {
  proxy: ProxyConfig;
  rules: AppRule[];
  domain_rules?: DomainRule[];
  settings: AppSettings;
}

export interface ProcessInfo {
  pid: number;
  name: string;
  path: string;
}

export interface PortInfo {
  port: number;
  protocol: string;
  state: string;
  local_addr: string;
}

export interface RunningProcessPortInfo {
  pid: number;
  name: string;
  path: string;
  ports: PortInfo[];
}

export interface ConnectionLog {
  id: string;
  timestamp: string;
  process_name: string;
  pid: number;
  target: string;
  protocol: string;
  status: 'success' | 'failed' | 'connecting';
  error_msg?: string | null;
}

export interface FileLockInfo {
  pid: number;
  name: string;
  path: string;
}
