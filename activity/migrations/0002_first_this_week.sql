ALTER TABLE reports ADD COLUMN first_this_week INTEGER;
ALTER TABLE totals ADD COLUMN first_this_week INTEGER;

DROP VIEW daily;
CREATE VIEW daily AS
SELECT day, count(*) AS estimated_users, sum(n) AS installations,
       sum(n > 1) AS multiple_installations, sum(unlinked) AS unlinked,
       CASE WHEN count(first_this_week) = count(*) THEN sum(first_this_week) END AS first_this_week
FROM (
  SELECT day, participant IS NULL AS unlinked, count(*) AS n,
         max(first_this_week) AS first_this_week
  FROM reports GROUP BY day, participant, coalesce(participant, installation)
) GROUP BY day
UNION ALL SELECT * FROM totals;

CREATE VIEW weekly AS
SELECT date(day, '-6 days', 'weekday 1') AS monday, count(*) AS days_with_data,
       CASE WHEN count(first_this_week) = count(*) AND sum(first_this_week) >= max(estimated_users)
            THEN sum(first_this_week) END AS unique_users,
       avg(estimated_users) AS average_users, max(estimated_users) AS busiest_day,
       sum(estimated_users) AS sum_of_days
FROM daily GROUP BY monday;
