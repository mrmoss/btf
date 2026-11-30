#include "msl/2d.hpp"
#include "asteroid.hpp"
#include "gate.hpp"
#include "ship.hpp"
#include "starfield.hpp"
#include "vec2.hpp"

#include <string>
#include <vector>

int main()
{
	srand(time(0));
	return msl::start_2d("BTF",800,600,false,{0,0,0,1});
}

int fps=0;
vec2 camera{0,0};
starfield_t bg;
std::vector<ship_t*> ships;
std::vector<gate_t*> gates;
std::vector<asteroid_t*> asteroids;

void setup()
{
	starfield_t::setup();
	ship_t::setup();
	gate_t::setup();
	asteroid_t::setup();

	ships.push_back(new ship_t({200,200}));

	ships[0]->spr=1;
	ships[0]->controlled=true;

	for(int xx=0;xx<20;++xx)
	{
		for(int yy=0;yy<20;++yy)
		{
			ships.push_back(new ship_t({200.0*xx,200.0*yy}));
			ships.back()->spr=1;
			ships.back()->speed=0;
			ships.back()->rot=0;
		}
	}

	gates.push_back(new gate_t({0,200}));
	gates.push_back(new gate_t({100000,-1000000}));
	gates[0]->mate=gates[1];
	gates[1]->mate=gates[0];
}

void loop(const double dt)
{
	fps=1/dt;

	if(msl::input_check_pressed(kb_escape))
	{
		for(auto& ii:gates)
			delete ii;
		gates.clear();
		for(auto& ii:ships)
			delete ii;
		ships.clear();
		for(auto& ii:asteroids)
			delete ii;
		asteroids.clear();
		msl::stop_2d();
	}

	bg.loop(dt);

	for(auto& ship:ships)
		ship->loop(dt,gates,ships);
	for(auto& gate:gates)
		gate->loop(dt);
	for(auto& asteroid:asteroids)
		asteroid->loop(dt,gates);

	if(msl::input_check(mb_left))
	{
		std::vector<asteroid_t> temp_asteroids;

		for(unsigned int ii=0;ii<asteroids.size();++ii)
		{
			if(asteroids[ii]->drawable(camera))
			{
				auto pos=asteroids[ii]->pos-camera;

				double radius=(double)asteroid_t::spr_small.width()/2.0;

				if(asteroids[ii]->size==1)
					radius=(double)asteroid_t::spr_medium.width()/2.0;
				else if(asteroids[ii]->size>1)
					radius=(double)asteroid_t::spr_large.width()/2.0;

				if(msl::point_distance(pos.x,pos.y,msl::mouse_x,msl::mouse_y)<radius)
				{
					if(asteroids[ii]->size>0)
					{
						for(int jj=0;jj<2;++jj)
						{
							asteroid_t temp(asteroids[ii]->pos);
							temp.size=asteroids[ii]->size-1;
							temp_asteroids.push_back(temp);
						}
					}

					delete asteroids[ii];
					asteroids.erase(asteroids.begin()+ii);
					--ii;
				}
			}
		}

		for(auto& temp:temp_asteroids)
			asteroids.push_back(new asteroid_t(temp));
	}

	if(msl::input_check('e')||msl::input_check('E'))
		asteroids.push_back(new asteroid_t(camera));

	if(ships.size()>0)
		camera=ships[0]->pos;
}

void draw()
{
	bg.draw_bottom(camera);

	for(auto& ship:ships)
		ship->draw(camera);

	for(auto& gate:gates)
		gate->draw(camera);

	for(auto& asteroid:asteroids)
		asteroid->draw(camera);

	bg.draw_top(camera);

	msl::draw_text(-msl::window_width/2.0,msl::window_height/2.0,
		"("+std::to_string(camera.x)+","+std::to_string(camera.y)+")    "+std::to_string(fps),
		msl::LEFT,msl::TOP);
}