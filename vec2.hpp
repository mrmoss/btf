#ifndef VEC2_HPP
#define VEC2_HPP

class vec2
{
	public:
		vec2(const double x,const double y):x(x),y(y)
		{}

		double x;
		double y;
};

inline vec2 operator+(const vec2& lhs,const vec2& rhs)
{
	return {lhs.x+rhs.x,lhs.y+rhs.y};
}

inline vec2 operator-(const vec2& lhs,const vec2& rhs)
{
	return {lhs.x-rhs.x,lhs.y-rhs.y};
}

inline vec2 operator*(const vec2& lhs,const double rhs)
{
	return {lhs.x*rhs,lhs.y*rhs};
}

inline vec2 operator/(const vec2& lhs,const double rhs)
{
	return {lhs.x/rhs,lhs.y/rhs};
}

inline vec2 operator-(const vec2& rhs)
{
	return {-rhs.x,-rhs.y};
}

inline vec2& operator+=(vec2& lhs,const vec2& rhs)
{
	lhs.x+=rhs.x;
	lhs.y+=rhs.y;
	return lhs;
}

inline vec2& operator-=(vec2& lhs,const vec2& rhs)
{
	lhs.x-=rhs.x;
	lhs.y-=rhs.y;
	return lhs;
}

inline vec2& operator*=(vec2& lhs,const double rhs)
{
	lhs.x*=rhs;
	lhs.y*=rhs;
	return lhs;
}

inline vec2& operator/=(vec2& lhs,const double rhs)
{
	lhs.x/=rhs;
	lhs.y/=rhs;
	return lhs;
}

#endif