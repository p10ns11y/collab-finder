export const S1_DESCRIPTION = 'Senior software engineer, TypeScript and Rust, nine years building product systems. Stockholm, open to remote.';
export const S1_DESCRIPTION_NO_PLACE = 'Senior software engineer, TypeScript and Rust, nine years building product systems.';

const row = (
  id: string,
  company: string,
  title: string,
  location: string,
  region: string,
  remote: 'remote' | 'hybrid' | 'onsite',
  posted: string | null,
  tags: ReadonlyArray<string>,
) => ({
  id,
  source: 'greenhouse',
  company,
  title,
  url: `https://jobs.example.com/${id}`,
  location,
  remote,
  region,
  role_tags: [...tags],
  seniority: 'senior',
  posted_at: posted,
  status: 'open' as const,
  status_checked_at: '2026-12-30T00:00:00Z',
});

export const S1_POOL = {
  version: 's1-place-fixture',
  checkedRange: { from: '2026-12-30T00:00:00Z', to: '2026-12-30T00:00:00Z' },
  rows: [
    row('us-remote', 'Coast Works', 'Senior Software Engineer, TypeScript and Rust', 'Remote, United States', 'US', 'remote', '2026-12-29', ['software', 'typescript', 'rust']),
    row('us-austin', 'Prairie Works', 'Senior Software Engineer, TypeScript', 'Austin, Texas', 'US', 'hybrid', '2026-12-28', ['software', 'typescript']),
    row('uk-london', 'Thames Works', 'Senior Software Engineer, TypeScript', 'London, United Kingdom', 'UK', 'hybrid', '2026-12-27', ['software', 'typescript']),
    row('eu-berlin', 'Spree Works', 'Senior Software Engineer', 'Berlin, Germany', 'EU', 'hybrid', '2026-12-20', ['software']),
    row('se-gbg', 'Gota Works', 'Senior Software Engineer', 'Gothenburg, Sweden', 'SE', 'hybrid', '2026-12-18', ['software']),
    row('se-sthlm', 'Malar Works', 'Senior Software Engineer', 'Stockholm, Sweden', 'SE', 'hybrid', '2026-12-16', ['software']),
    row('remote-se', 'Nordic Remote', 'Senior Software Engineer', 'Remote, Sweden', 'SE', 'remote', '2026-12-14', ['software']),
    row('remote-eu', 'Europe Remote', 'Senior Software Engineer', 'Remote, European Union', 'EU', 'remote', '2026-12-12', ['software']),
    row('remote-any', 'World Remote', 'Senior Software Engineer', 'Remote', 'remote-anywhere', 'remote', '2026-12-10', ['software']),
    row('unknown-posted', 'Unknown Date Works', 'Senior Software Engineer', 'Stockholm, Sweden', 'SE', 'hybrid', null, ['software']),
    row('uk-onsite', 'Thames Onsite', 'Senior Software Engineer', 'London, United Kingdom', 'UK', 'onsite', '2026-12-09', ['software']),
    {
      ...row('remote-unknown', 'Open Remote', 'Senior Software Engineer', 'Remote', 'EU', 'remote', '2026-12-11', ['software']),
      region: null,
    },
  ],
};

export const STOCKHOLM_ONLY_POOL = {
  version: 's1-stockholm-only',
  checkedRange: { from: '2026-12-30T00:00:00Z', to: '2026-12-30T00:00:00Z' },
  rows: [
    row('se-sthlm', 'Malar Works', 'Senior Software Engineer', 'Stockholm, Sweden', 'SE', 'hybrid', '2026-12-16', ['software']),
    row('se-gbg', 'Gota Works', 'Senior Software Engineer', 'Gothenburg, Sweden', 'SE', 'hybrid', '2026-12-18', ['software']),
    row('remote-se', 'Nordic Remote', 'Senior Software Engineer', 'Remote, Sweden', 'SE', 'remote', '2026-12-14', ['software']),
  ],
};
