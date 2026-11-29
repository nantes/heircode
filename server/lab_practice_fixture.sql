-- New isolated practice fixture, not a refill or conversion of existing players.
-- Requires base lab schema and lab_equipment_schema.sql.
BEGIN;
DO $$
DECLARE p TEXT; n INTEGER; u INTEGER; c TEXT; shape TEXT; ability TEXT;
BEGIN
 IF EXISTS(SELECT 1 FROM lab_players WHERE id IN('practice_demo_a','practice_demo_bot')) THEN
  RAISE EXCEPTION 'Practice fixture exists. Preserve consequences; use a new isolated database for a fresh fixture.';
 END IF;
 FOREACH p IN ARRAY ARRAY['practice_demo_a','practice_demo_bot'] LOOP
  INSERT INTO lab_players(id)VALUES(p);
  FOR n IN 1..3 LOOP
   shape:=(ARRAY['triangle','square','circle'])[n];
   ability:=(ARRAY['FiloEstocada','PlacaFortaleza','OrbeSingularidad'])[n];
   INSERT INTO entities(shape_type,hp_gen,speed_gen,power_gen,energy_gen)VALUES(shape,100,10,20,30)RETURNING id INTO u;
   INSERT INTO lab_owned_units(entity_id,player_id)VALUES(u,p);
   c:=p||'_chip_'||n;
   INSERT INTO lab_class_chips(id,player_id,class)VALUES(c,p,shape);
   INSERT INTO lab_chip_assignments(chip_id,entity_id,ability)VALUES(c,u,ability);
  END LOOP;
 END LOOP;
END $$;
COMMIT;
