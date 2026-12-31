import type { DestinationKind, Move } from './direction-machine.ts';

export const KIND_LABEL: Readonly<Record<DestinationKind, string>> = {
  listing: 'Job listing',
  project: 'Project',
  collaboration: 'Collaboration',
  study: 'Study path',
  person: 'Person',
  skill: 'Skill',
};

export const KIND_PLURAL: Readonly<Record<DestinationKind, string>> = {
  listing: 'Job listings',
  project: 'Projects',
  collaboration: 'Collaborations',
  study: 'Study paths',
  person: 'People',
  skill: 'Skills',
};

export const KIND_APPROVAL: Readonly<Record<DestinationKind, string>> = {
  listing: 'Review your CV emphasis and answers. You submit on the employer’s form.',
  project: 'Review your contribution or proposal. You start it or send it yourself.',
  collaboration: 'Review your message and terms. You send it yourself.',
  study: 'Review your study plan. Any enrolment, payment or sign-up needs your own decision.',
  person: 'Review the exact message and recipient. You send it yourself.',
  skill: 'Confirm adding this skill to your own plan. Nothing is sent.',
};

export const KIND_HANDOFF: Readonly<Record<DestinationKind, string>> = {
  listing: 'Open the employer’s form. You press Submit.',
  project: 'Open the project. You start or send your contribution.',
  collaboration: 'Open the collaboration call. You send your message.',
  study: 'Open the study path. You decide before enrolling or paying.',
  person: 'Open the public profile. You send your message yourself.',
  skill: 'Add this skill to your own plan. Nothing is sent.',
};

type DistributiveOmit<T, K extends PropertyKey> = T extends unknown ? Omit<T, K> : never;

export type BundledMove = DistributiveOmit<Move, 'checkedAt'>;

export type BundledEntry = {
  move: BundledMove;
  tags: ReadonlyArray<string>;
  location: string | null;
  remote: 'remote' | 'hybrid' | 'onsite' | 'unknown';
  region: string | null;
  requiredLanguage: string | null;
  flagReason?: string;
  flagCode?: string;
  gaps: ReadonlyArray<string>;
};

export const BUNDLED_CATALOG: ReadonlyArray<BundledEntry> = [
  {
    move: {
      id: 'project:open-storage-wal',
      kind: 'project',
      title: 'Open-source distributed storage engine',
      source: 'bundled-projects',
      postedAt: '2026-11-10',
      reason: 'Moves you toward platform work with public systems code.',
      organisation: 'Open Storage Collective',
      url: 'https://github.com/topics/distributed-systems',
    },
    tags: ['go', 'golang', 'postgres', 'backend', 'distributed', 'storage', 'rust', 'platform', 'systems', 'infrastructure'],
    location: 'Remote',
    remote: 'remote',
    region: 'remote-anywhere',
    requiredLanguage: null,
    gaps: ['Read the contribution guide and licence before opening a pull request.'],
  },
  {
    move: {
      id: 'project:web-a11y-primitives',
      kind: 'project',
      title: 'Accessible web UI primitives toolkit',
      source: 'bundled-projects',
      postedAt: '2026-11-08',
      reason: 'Shows strong client architecture and accessibility craft in public.',
      organisation: 'Open Web Standards Guild',
      url: 'https://github.com/topics/accessibility',
    },
    tags: ['react', 'typescript', 'javascript', 'frontend', 'fullstack', 'css', 'web', 'product'],
    location: 'Remote',
    remote: 'remote',
    region: 'remote-anywhere',
    requiredLanguage: null,
    gaps: ['Check open issues tagged good-first-issue and confirm the licence.'],
  },
  {
    move: {
      id: 'project:ml-eval-harness',
      kind: 'project',
      title: 'Open evaluation suite for inference latency',
      source: 'bundled-projects',
      postedAt: '2026-11-12',
      reason: 'Builds measurable evaluation work that model teams ask for.',
      organisation: 'Open Eval Working Group',
      url: 'https://github.com/topics/machine-learning',
    },
    tags: ['python', 'ml', 'machine', 'learning', 'llm', 'inference', 'ai', 'data', 'eval', 'model'],
    location: 'Remote',
    remote: 'remote',
    region: 'remote-anywhere',
    requiredLanguage: null,
    gaps: ['Confirm benchmark dataset licence before publishing results.'],
  },
  {
    move: {
      id: 'collab:rfc-reliability-group',
      kind: 'collaboration',
      title: 'Systems reliability working group (open call)',
      source: 'bundled-collaborations',
      postedAt: '2026-11-05',
      reason: 'Connects you with engineers designing production reliability patterns.',
      organisation: 'Reliability Notes Group',
      url: 'https://github.com/topics/site-reliability-engineering',
    },
    tags: ['backend', 'platform', 'distributed', 'go', 'postgres', 'rust', 'systems', 'infrastructure', 'software'],
    location: 'Remote',
    remote: 'remote',
    region: 'remote-anywhere',
    requiredLanguage: null,
    gaps: ['Confirm time-zone schedule and shared authorship terms before committing.'],
  },
  {
    move: {
      id: 'collab:local-nordic-systems-circle',
      kind: 'collaboration',
      title: 'Nordic engineering design review circle',
      source: 'bundled-collaborations',
      postedAt: '2026-11-11',
      reason: 'Peer design reviews across frontend, backend and data systems.',
      organisation: 'Nordic Builders Circle',
      url: 'https://github.com/topics/software-architecture',
    },
    tags: ['software', 'fullstack', 'frontend', 'backend', 'typescript', 'react', 'python', 'ml', 'leadership'],
    location: 'Stockholm, Sweden',
    remote: 'hybrid',
    region: 'SE',
    requiredLanguage: 'Swedish',
    gaps: ['Check session cadence and whether remote attendance is open.'],
  },
  {
    move: {
      id: 'study:distributed-storage-path',
      kind: 'study',
      title: 'Study path: distributed storage and consensus',
      source: 'bundled-study',
      postedAt: '2026-10-28',
      reason: 'Builds the one systems skill senior platform listings ask for.',
      provider: 'MIT OpenCourseWare / Public Systems Syllabus',
      url: 'https://pdos.csail.mit.edu/6.824/',
    },
    tags: ['go', 'golang', 'postgres', 'backend', 'distributed', 'platform', 'systems', 'rust', 'java', 'kotlin'],
    location: null,
    remote: 'remote',
    region: 'remote-anywhere',
    requiredLanguage: null,
    gaps: ['Set aside 4 to 6 hours a week to implement the lab exercises yourself.'],
  },
  {
    move: {
      id: 'study:state-machines-and-web-a11y',
      kind: 'study',
      title: 'Study path: state machines and web accessibility',
      source: 'bundled-study',
      postedAt: '2026-11-01',
      reason: 'Deepens architecture and accessibility craft for senior web roles.',
      provider: 'W3C WAI / Open Web Docs',
      url: 'https://www.w3.org/WAI/ARIA/apg/',
    },
    tags: ['react', 'typescript', 'javascript', 'frontend', 'fullstack', 'web', 'product', 'software'],
    location: null,
    remote: 'remote',
    region: 'remote-anywhere',
    requiredLanguage: null,
    gaps: ['Pair reading with auditing one live screen with keyboard and screen reader.'],
  },
  {
    move: {
      id: 'study:production-ml-evals',
      kind: 'study',
      title: 'Study path: production model evaluation and serving',
      source: 'bundled-study',
      postedAt: '2026-11-04',
      reason: 'Covers offline evals, serving budgets and failure analysis.',
      provider: 'Open ML Systems Syllabus',
      url: 'https://fullstackdeeplearning.com/',
    },
    tags: ['ml', 'machine', 'learning', 'llm', 'python', 'ai', 'inference', 'data'],
    location: null,
    remote: 'remote',
    region: 'remote-anywhere',
    requiredLanguage: null,
    gaps: ['Verify course revision date and keep compute costs bounded.'],
  },
  {
    move: {
      id: 'person:postgres-hackers-public',
      kind: 'person',
      title: 'PostgreSQL community maintainers (public mailing list)',
      source: 'bundled-people',
      postedAt: '2026-11-15',
      reason: 'Public technical forum where storage and database engineers review real patches.',
      publicProfileUrl: 'https://www.postgresql.org/list/',
    },
    tags: ['postgres', 'sql', 'backend', 'distributed', 'go', 'systems', 'platform', 'data'],
    location: 'Remote',
    remote: 'remote',
    region: 'remote-anywhere',
    requiredLanguage: null,
    gaps: ['Read recent public threads before writing; never share private details.'],
  },
  {
    move: {
      id: 'person:web-standards-maintainers',
      kind: 'person',
      title: 'Open web standards contributors (public working group)',
      source: 'bundled-people',
      postedAt: '2026-11-14',
      reason: 'Public forum for engineers building accessible, resilient web apps.',
      publicProfileUrl: 'https://www.w3.org/groups/',
    },
    tags: ['react', 'typescript', 'javascript', 'frontend', 'fullstack', 'software', 'web', 'product'],
    location: 'Remote',
    remote: 'remote',
    region: 'remote-anywhere',
    requiredLanguage: null,
    gaps: ['Keep outreach to public professional channels and clear technical questions.'],
  },
  {
    move: {
      id: 'person:ml-systems-forum',
      kind: 'person',
      title: 'Open ML systems practitioners (public forum)',
      source: 'bundled-people',
      postedAt: '2026-11-12',
      reason: 'Public technical discussions on model serving and evaluation.',
      publicProfileUrl: 'https://discuss.pytorch.org/',
    },
    tags: ['ml', 'machine', 'learning', 'llm', 'python', 'ai', 'inference'],
    location: 'Remote',
    remote: 'remote',
    region: 'remote-anywhere',
    requiredLanguage: null,
    gaps: ['Review posting norms before asking or answering in public threads.'],
  },
];
