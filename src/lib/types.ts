export type Kind = 'manual' | 'job'
export type Status =
  | 'unscheduled' | 'upcoming' | 'snoozed' | 'overdue' | 'done' | 'skipped' | 'paused'
  | 'running' | 'succeeded' | 'failed' | 'missed' | 'interrupted'
export type Scope = 'this' | 'following' | 'all'

export interface Calendar { id: string; name: string; color: string; sort: number; hidden: boolean }

export interface Item {
  ref: string; event_id: string; occurrence: string; calendar_id: string; calendar: string
  kind: Kind; title: string; start: string | null; end: string | null; local: string | null; tz: string
  all_day: boolean; repeat: string | null; moved: boolean; status: Status
  snoozed_until: string | null; done_at: string | null; checked: string[]; checklist_total: number
  attachments: number; run_id: string | null
}

export interface Check { id: string; text: string }
export interface Snippet { label: string; text: string }
export interface Link { label: string; url: string }
export interface Attachment { id: string; name: string; path: string; linked: boolean; size: number; exists: boolean }

export interface Job {
  run: string; with: string | null; args: string[]; env: Record<string, string | null>; cwd: string | null
  timeout: number; retries: number; retry_delay: number; if_missed: 'run' | 'skip' | 'always'; grace: number
  notify_success: boolean; notify_failure: boolean
}

export interface EventData {
  id: string; key: string | null; calendar_id: string; calendar: string; kind: Kind; title: string; notes: string
  start: string | null; tz: string; duration: number; all_day: boolean; repeat: string | null; remind: number[]
  checklist: Check[]; copy: Snippet[]; links: Link[]; job: Job | null; enabled: boolean; attachments: Attachment[]
}

export interface Detail { event: EventData; item: Item }

export interface Run {
  id: string; event_id: string; title: string; scheduled_for: string | null; trigger: string; attempt: number
  status: 'running' | 'success' | 'failed' | 'timeout' | 'interrupted' | 'stopped' | 'missed'
  exit_code: number | null; started_at: string; finished_at: string | null; error: string | null
}

export interface Notice {
  id: number; kind: 'reminder' | 'job_ok' | 'job_failed' | 'missed' | 'done'
  event_id: string | null; occurrence: string | null; title: string; body: string; created_at: string
}

export interface Settings {
  timezone: string; system_timezone: string; zones: string[]; companion: boolean; autostart: boolean
  home: string; old_app: string | null
  cli: { bundled: string | null; tidy: boolean; tidyctl: boolean; supported: boolean; dir?: string }
}

export type Pose = 'puzzled' | 'approve' | 'working' | 'alert' | 'files' | 'failed' | 'sleeping' | 'celebrate'
