-- Tagtime 1.0: project and tag colours, archived projects and editing finished entries.
begin;

alter table tagtime.projects
    add column color text not null default 'blue'
        check (color in ('blue', 'green', 'amber', 'pink', 'violet', 'teal', 'red', 'gray')),
    add column archived boolean not null default false;

-- Give existing projects distinct colours instead of painting them all blue.
update tagtime.projects as project
   set color = (array['blue', 'green', 'amber', 'pink', 'violet', 'teal', 'red', 'gray'])
               [(ranked.position - 1) % 8 + 1]
  from (
        select id, row_number() over (partition by user_id order by lower(name), id) as position
          from tagtime.projects
       ) as ranked
 where ranked.id = project.id;

-- A tag without its own colour uses the colour of its project.
alter table tagtime.tags
    add column color text
        check (color in ('blue', 'green', 'amber', 'pink', 'violet', 'teal', 'red', 'gray'));

grant insert (color), update (color, archived) on tagtime.projects to authenticated;
grant insert (color), update (color) on tagtime.tags to authenticated;

-- Clients cannot update entries directly, so finished entries change through this function.
-- The composite foreign keys keep the project and tag inside the owner's data.
create function tagtime.update_entry(
    entry_id uuid,
    new_project_id uuid,
    new_tag_id uuid,
    new_started_at timestamptz,
    new_stopped_at timestamptz
) returns void
    language plpgsql security definer set search_path = ''
    as $$
    begin
        if new_started_at is null or new_stopped_at is null or new_stopped_at < new_started_at then
            raise exception 'The entry must end after it starts.' using errcode = '22023';
        end if;
        if new_stopped_at > clock_timestamp() + interval '1 minute' then
            raise exception 'The entry cannot end in the future.' using errcode = '22023';
        end if;
        update tagtime.entries
           set project_id = new_project_id,
               tag_id = new_tag_id,
               started_at = new_started_at,
               stopped_at = new_stopped_at
         where id = entry_id and user_id = (select auth.uid()) and stopped_at is not null;
        if not found then
            raise exception 'The entry was not found.' using errcode = 'P0002';
        end if;
    end;
    $$;

revoke all on function tagtime.update_entry(uuid, uuid, uuid, timestamptz, timestamptz)
    from public, anon, authenticated;
grant execute on function tagtime.update_entry(uuid, uuid, uuid, timestamptz, timestamptz)
    to authenticated;

notify pgrst, 'reload schema';
commit;
