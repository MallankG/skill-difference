// What is popular on skills.sh, for everything or for one use such as design.

import { call, type Listed, type UseCase } from "../api.ts";
import { compact } from "../lib/format.ts";
import { Button, Empty, Head, Loaded, Loading, Section } from "../parts/basics.tsx";
import { go, href } from "../router.ts";
import { useLoad } from "../store.ts";
import { t } from "../text/index.ts";
import { Badge } from "../ui/badge.tsx";
import { skillHref } from "./skills.tsx";

const USE_CASES = Object.keys(t.discover.names) as UseCase[];

export function DiscoverScreen({ useCase }: { useCase: string | undefined }) {
  const chosen = USE_CASES.find((id) => id === useCase);
  return (
    <div className="scroll page" data-scroll>
      <Head title={t.nav.discover} about={t.discover.about}>
        <Button icon="search" onClick={() => go("install")}>{t.discover.search}</Button>
      </Head>
      <nav className="use-cases" aria-label={t.discover.useCases}>
        <a href={href("discover")} aria-current={chosen ? undefined : "page"}>{t.discover.all}</a>
        {USE_CASES.map((id) => (
          <a key={id} href={href("discover", id)} aria-current={chosen === id ? "page" : undefined}>{t.discover.names[id]}</a>
        ))}
      </nav>
      {chosen ? <OneUse key={chosen} id={chosen} /> : <Everything />}
    </div>
  );
}

function Everything() {
  const { data, error, loading, reload } = useLoad(() => call("market.trends", {}), []);
  if (loading) return <Loading />;
  return (
    <Loaded data={data} error={error} retry={reload}>
      {(found) => (
        <>
          <p className="muted how">{t.discover.how}</p>
          <div className="columns">
            <Ranking title={t.discover.trending} skills={found.trending} />
            <Ranking title={t.discover.popular} skills={found.popular} />
          </div>
          <h2 className="by-use">{t.discover.byUse}</h2>
          <p className="muted">{t.discover.sorted}</p>
          <div className="columns">
            {found.use_cases.map(({ id, skills }) => (
              <Section
                key={id}
                flush={skills.length > 0}
                title={t.discover.names[id]}
                actions={<Button small label={t.discover.seeAllOf(t.discover.names[id])} onClick={() => go("discover", id)}>{t.discover.seeAll}</Button>}
              >
                {skills.length === 0 ? <p className="muted">{t.discover.none}</p> : <Rows skills={skills} />}
              </Section>
            ))}
          </div>
        </>
      )}
    </Loaded>
  );
}

function OneUse({ id }: { id: UseCase }) {
  const { data, error, loading, reload } = useLoad(() => call("market.use_case", { id }), [id]);
  if (loading) return <Loading />;
  return (
    <Loaded data={data} error={error} retry={reload}>
      {(found) => found.trending.length + found.popular.length === 0 ? <Empty title={t.discover.none} /> : (
        <>
          {found.trending.length > 0 && <Ranking title={t.discover.trending} skills={found.trending} />}
          {found.popular.length > 0 && <Ranking title={t.discover.popular} skills={found.popular} />}
          <p className="muted">{t.discover.how} {t.discover.sorted}</p>
        </>
      )}
    </Loaded>
  );
}

function Ranking({ title, skills }: { title: string; skills: Listed[] }) {
  return (
    <Section flush={skills.length > 0} title={title}>
      {skills.length === 0 ? <p className="muted">{t.discover.none}</p> : <Rows skills={skills} ranked trending={title === t.discover.trending} />}
    </Section>
  );
}

function Rows({ skills, ranked, trending }: { skills: Listed[]; ranked?: boolean; trending?: boolean }) {
  return (
    <ol className="lines market">
      {skills.map((skill, index) => (
        <li key={skill.id}>
          {ranked && <span className="rank" aria-hidden="true">{index + 1}</span>}
          <div>
            <strong>{skill.name}</strong>
            <a className="muted" href={skill.page} target="_blank" rel="noreferrer" aria-label={t.find.page(skill.name)}>{skill.source}</a>
            <span className="found-facts">
              <span className="muted">{t.install.installs(skill.installs, compact(skill.installs))}</span>
              {trending && skill.recent !== null && <span>{t.discover.recent(compact(skill.recent))}</span>}
              {skill.is_trending && !trending && <Badge variant="secondary">{t.discover.rising}</Badge>}
            </span>
          </div>
          {skill.installed_id
            ? <a href={skillHref(skill.installed_id)}><Badge variant="success">{t.find.installed}</Badge></a>
            : <Button small label={t.install.lookAt(skill.name)} onClick={() => go("install", "look", skill.from)}>{t.install.look}</Button>}
        </li>
      ))}
    </ol>
  );
}
