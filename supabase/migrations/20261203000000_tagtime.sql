begin;

create schema tagtime;
revoke all on schema tagtime from public, anon, authenticated;
grant usage on schema tagtime to authenticated;

create table tagtime.projects (
    id uuid primary key default gen_random_uuid(),
    user_id uuid not null default auth.uid() references auth.users (id) on delete cascade,
    name text not null check (char_length(btrim(name)) between 1 and 120),
    unique (id, user_id)
);

create unique index projects_user_name_idx
    on tagtime.projects (user_id, lower(name));

create table tagtime.tags (
    id uuid primary key default gen_random_uuid(),
    user_id uuid not null default auth.uid(),
    project_id uuid not null,
    name text not null check (char_length(btrim(name)) between 1 and 120),
    foreign key (project_id, user_id) references tagtime.projects (id, user_id) on delete cascade,
    unique (id, project_id, user_id)
);

create unique index tags_project_name_idx
    on tagtime.tags (project_id, lower(name));

create table tagtime.entries (
    id uuid primary key default gen_random_uuid(),
    user_id uuid not null default auth.uid() references auth.users (id) on delete cascade,
    project_id uuid not null,
    tag_id uuid,
    started_at timestamptz not null default clock_timestamp(),
    stopped_at timestamptz check (stopped_at >= started_at),
    foreign key (project_id, user_id) references tagtime.projects (id, user_id),
    foreign key (tag_id, project_id, user_id) references tagtime.tags (id, project_id, user_id)
);

create unique index entries_running_user_idx on tagtime.entries (user_id) where stopped_at is null;
create index entries_history_idx on tagtime.entries (user_id, started_at desc, id desc);
create index entries_project_tag_idx on tagtime.entries (project_id, tag_id);

alter table tagtime.projects enable row level security;
alter table tagtime.tags enable row level security;
alter table tagtime.entries enable row level security;

create policy own_projects on tagtime.projects for all to authenticated
    using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id);
create policy own_tags on tagtime.tags for all to authenticated
    using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id);
create policy own_entries on tagtime.entries for all to authenticated
    using ((select auth.uid()) = user_id) with check ((select auth.uid()) = user_id);

grant select, delete on tagtime.projects, tagtime.tags to authenticated;
grant insert (name), update (name) on tagtime.projects to authenticated;
grant insert (project_id, name), update (name) on tagtime.tags to authenticated;
grant select on tagtime.entries to authenticated;
grant insert (id, project_id, tag_id) on tagtime.entries to authenticated;

-- Run narrowly scoped operations because clients have read and start access only.
create function tagtime.stop_timer(entry_id uuid) returns void
    language sql security definer set search_path = ''
    as $$
        update tagtime.entries
           set stopped_at = greatest(started_at, clock_timestamp())
         where id = entry_id and user_id = (select auth.uid()) and stopped_at is null;
    $$;

create function tagtime.delete_entry(entry_id uuid) returns void
    language sql security definer set search_path = ''
    as $$
        delete from tagtime.entries
         where id = entry_id and user_id = (select auth.uid()) and stopped_at is not null;
    $$;

revoke all on function tagtime.stop_timer(uuid), tagtime.delete_entry(uuid) from public, anon, authenticated;
grant execute on function tagtime.stop_timer(uuid), tagtime.delete_entry(uuid) to authenticated;

notify pgrst, 'reload schema';
commit;
