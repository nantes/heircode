-- Explicit NEW fixture only. Run in an isolated test database after lab schemas.
-- Never replenishes an existing/depleted player or touches legacy chips.
BEGIN;
DO $$
DECLARE p TEXT; n INTEGER; u INTEGER; c TEXT;
BEGIN
 IF EXISTS(SELECT 1 FROM lab_players WHERE id IN('equipment_demo_a','equipment_demo_b')) THEN
  RAISE EXCEPTION 'Demo already exists. Preserve its consequences; create another isolated database to start fresh.';
 END IF;
 FOREACH p IN ARRAY ARRAY['equipment_demo_a','equipment_demo_b'] LOOP
  INSERT INTO lab_players(id)VALUES(p);
  FOR n IN 1..3 LOOP
   INSERT INTO entities(shape_type,hp_gen,speed_gen,power_gen,energy_gen)VALUES('triangle',100,10,20,30)RETURNING id INTO u;
   INSERT INTO lab_owned_units(entity_id,player_id)VALUES(u,p);
   c:=p||'_filo_'||n;
   INSERT INTO lab_class_chips(id,player_id,class)VALUES(c,p,'triangle');
  END LOOP;
  INSERT INTO lab_class_chips(id,player_id,class)VALUES(p||'_filo_spare',p,'triangle');
 END LOOP;
END $$;
COMMIT;
