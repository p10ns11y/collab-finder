import type { DestinationKind } from './direction-machine.ts';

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
