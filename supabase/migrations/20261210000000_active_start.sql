-- Tagtime 1.1: move the start of the running timer.
begin;

-- Clients cannot update entries directly, so the running entry's start changes through this function.
create function tagtime.set_active_start(entry_id uuid, new_started_at timestamptz) returns void
    language plpgsql security definer set search_path = ''
    as $$
    begin
        if new_started_at is null then
            raise exception 'The start is required.' using errcode = '22023';
        end if;
        if new_started_at > clock_timestamp() + interval '1 minute' then
            raise exception 'The timer cannot start in the future.' using errcode = '22023';
        end if;
        update tagtime.entries
           set started_at = least(new_started_at, clock_timestamp())
         where id = entry_id and user_id = (select auth.uid()) and stopped_at is null;
        if not found then
            raise exception 'The running entry was not found.' using errcode = 'P0002';
        end if;
    end;
    $$;

revoke all on function tagtime.set_active_start(uuid, timestamptz) from public, anon, authenticated;
grant execute on function tagtime.set_active_start(uuid, timestamptz) to authenticated;

notify pgrst, 'reload schema';
commit;
