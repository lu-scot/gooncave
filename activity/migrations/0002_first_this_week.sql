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
