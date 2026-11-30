#include "ship.hpp"

#include "msl/2d_util.hpp"
#include "msl/glut_input.hpp"

msl::sprite ship_t::spr_m_shuttle;
msl::sprite ship_t::spr_m_cargo;
msl::sprite ship_t::spr_m_satelite;
msl::sprite ship_t::spr_m_station;

mask_t ship_t::mask_m_shuttle;
mask_t ship_t::mask_m_cargo;
mask_t ship_t::mask_m_satelite;
mask_t ship_t::mask_m_station;

ship_t::ship_t(const vec2& pos,const double dir):jumpable_t(pos,dir)
{}

void ship_t::setup()
{
	spr_m_shuttle.open("images/m_shuttle.png");
	spr_m_cargo.open("images/m_cargo.png");
	spr_m_satelite.open("images/m_satelite.png");
	spr_m_station.open("images/m_station.png");

	mask_m_shuttle.circles_local.push_back({{0,0},10});

	mask_m_cargo.circles_local.push_back({{13,0},8});
	mask_m_cargo.circles_local.push_back({{3,0},10});
	mask_m_cargo.circles_local.push_back({{-13,0},8});
	mask_m_cargo.circles_local.push_back({{-5,13},8});
	mask_m_cargo.circles_local.push_back({{-5,-13},8});

	mask_m_satelite.circles_local.push_back({{-26,-7},6});
	mask_m_satelite.circles_local.push_back({{-18,-5},7});
	mask_m_satelite.circles_local.push_back({{-10,-3},9});
	mask_m_satelite.circles_local.push_back({{0,9},6});
	mask_m_satelite.circles_local.push_back({{0,-1},10});
	mask_m_satelite.circles_local.push_back({{0,-11},6});
	mask_m_satelite.circles_local.push_back({{10,-3},9});
	mask_m_satelite.circles_local.push_back({{18,-5},7});
	mask_m_satelite.circles_local.push_back({{26,-7},6});
}

void ship_t::loop(const double dt,const std::vector<gate_t*>& gates,const std::vector<ship_t*>& ships)
{
	if(spr==0)
		mask=mask_m_shuttle;
	else if(spr==1)
		mask=mask_m_cargo;
	else if(spr==2)
		mask=mask_m_satelite;
	else
		mask=mask_m_station;

	pos+=mov;

	if(controlled)
	{
		if(msl::input_check('w')||msl::input_check('W'))
			mov+=vec2(cos(dir),sin(dir))*speed*dt;
		if(msl::input_check('s')||msl::input_check('S'))
			mov-=vec2(cos(dir),sin(dir))*speed*dt;

		if(msl::input_check_pressed('1'))
			spr=0;
		if(msl::input_check_pressed('2'))
			spr=1;
		if(msl::input_check_pressed('3'))
			spr=2;
		if(msl::input_check_pressed('4'))
			spr=3;

		if(msl::input_check('a')||msl::input_check('A'))
			dir+=rot*dt;
		if(msl::input_check('d')||msl::input_check('D'))
			dir-=rot*dt;
	}

	if(mov.x>max_speed)
		mov.x=max_speed;
	if(mov.x<-max_speed)
		mov.x=-max_speed;
	if(mov.y>max_speed)
		mov.y=max_speed;
	if(mov.y<-max_speed)
		mov.y=-max_speed;

	while(dir<0)
		dir+=2*M_PI;
	while(dir>=2*M_PI)
		dir-=2*M_PI;

	update_jumpable(dt,gates);

	mask.pos=pos;
	mask.dir=dir;
	mask.loop();

	bool collision=false;

	for(auto mm:ships)
	{
		if(this!=mm&&mask_t::collision(mask,mm->mask))
		{
			collision=true;
			break;
		}
	}

	if(collision)
		color={1,0,0,0.5};
	else
		color={0,1,0,0.5};
}

void ship_t::draw(const vec2& camera)
{
	if(drawable(camera))
	{
		vec2 draw_pos=-camera;

		spr_m_station.draw(draw_pos.x,draw_pos.y);

		draw_pos+=pos;

		if(msl::input_check(mb_left))
			msl::draw_line(draw_pos.x,draw_pos.y,msl::mouse_x,msl::mouse_y,{0,0.8,0.2,0.8});

		if(spr==0)
			spr_m_shuttle.draw(draw_pos.x,draw_pos.y,dir*180.0/M_PI);
		else if(spr==1)
			spr_m_cargo.draw(draw_pos.x,draw_pos.y,dir*180.0/M_PI);
		else if(spr==2)
			spr_m_satelite.draw(draw_pos.x,draw_pos.y,dir*180.0/M_PI);
		else
			spr_m_station.draw(draw_pos.x,draw_pos.y,dir*180.0/M_PI);

		//mask.draw(camera,color);
	}
}